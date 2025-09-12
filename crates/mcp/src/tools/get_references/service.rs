use std::sync::Arc;

use database::querying::QueryingService;
use tokio::time::{Duration, timeout};

use crate::tools::file_reader_utils::read_file_chunks;
use crate::tools::get_references::input::GetReferencesToolInput;
use crate::tools::get_references::output::{
    GetReferencesToolItemInfoOutput, GetReferencesToolItemOutput, GetReferencesToolOutput,
};
use crate::tools::get_references::repository::GetReferencesRepository;
use crate::tools::repository::DEFAULT_PAGE_SIZE;
use database::graph::RelationshipTypeMapping;

const FILE_READ_TIMEOUT_SECONDS: u64 = 10;
const SURROUNDING_LINES: i64 = 2;

pub struct GetReferencesService {
    repository: GetReferencesRepository,
}

impl GetReferencesService {
    pub fn new(querying_service: Arc<dyn QueryingService>) -> Self {
        Self {
            repository: GetReferencesRepository::new(querying_service),
        }
    }

    pub fn get_references(
        &self,
        input: GetReferencesToolInput,
    ) -> Result<GetReferencesToolOutput, rmcp::ErrorData> {
        let results = self.repository.query_references(input.clone())?;

        let total_results = results.len();
        let mut next_page = None;
        if (total_results as u64) >= DEFAULT_PAGE_SIZE {
            next_page = Some(input.page + 1);
        }

        if results.is_empty() {
            return Ok(GetReferencesToolOutput::empty());
        }

        // Prepare file chunks to read
        let file_chunks: Vec<(String, usize, usize)> = results
            .iter()
            .map(|item| {
                let chunk_start_line =
                    (item.reference_start_line - SURROUNDING_LINES).max(item.definition_start_line);
                let chunk_end_line =
                    (item.reference_end_line + SURROUNDING_LINES).min(item.definition_end_line);

                (
                    item.definition_primary_file_path.clone(),
                    chunk_start_line as usize,
                    chunk_end_line as usize,
                )
            })
            .collect();

        // Read all files concurrently
        let file_contents = self.read_reference_chunks(file_chunks);

        // Build final results with content
        let mut file_read_errors = Vec::new();
        let references: Vec<GetReferencesToolItemOutput> = results
            .into_iter()
            .zip(file_contents)
            .map(|(item, content_result)| {
                let context = match content_result {
                    Ok(c) => c.trim().to_string(),
                    Err(_) => {
                        file_read_errors.push(item.definition_primary_file_path.clone());
                        "".to_string()
                    }
                };

                GetReferencesToolItemOutput {
                    reference_type: RelationshipTypeMapping::new()
                        .get_type_name(item.reference_type)
                        .to_string(),
                    location: format!(
                        "{}:L{}-{}",
                        item.definition_primary_file_path,
                        item.reference_start_line,
                        item.reference_end_line
                    ),
                    context,
                    info: GetReferencesToolItemInfoOutput {
                        referenced_by: item.definition_name.clone(),
                        referenced_by_location: format!(
                            "{}:L{}-{}",
                            item.definition_primary_file_path,
                            item.definition_start_line,
                            item.definition_end_line
                        ),
                        referenced_by_type: item.definition_type.clone(),
                        referenced_by_fqn: item.definition_fqn.clone(),
                    },
                }
            })
            .collect();

        Ok(GetReferencesToolOutput {
            references,
            next_page,
            system_message: self.get_system_message(
                input,
                file_read_errors,
                total_results,
                next_page,
            ),
        })
    }

    fn read_reference_chunks(
        &self,
        file_chunks: Vec<(String, usize, usize)>,
    ) -> Vec<std::io::Result<String>> {
        tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current().block_on(async {
                match timeout(
                    Duration::from_secs(FILE_READ_TIMEOUT_SECONDS),
                    read_file_chunks(file_chunks.clone()),
                )
                .await
                {
                    Ok(Ok(results)) => results,
                    Ok(Err(e)) => file_chunks
                        .iter()
                        .map(|_| {
                            Err(std::io::Error::new(
                                e.kind(),
                                format!("Failed to read file chunks: {}.", e),
                            ))
                        })
                        .collect(),
                    Err(_) => file_chunks
                        .iter()
                        .map(|_| {
                            Err(std::io::Error::new(
                                std::io::ErrorKind::TimedOut,
                                "File reading operation timed out.",
                            ))
                        })
                        .collect(),
                }
            })
        })
    }

    fn get_system_message(
        &self,
        input: GetReferencesToolInput,
        file_read_errors: Vec<String>,
        total_results: usize,
        next_page: Option<u64>,
    ) -> Option<String> {
        let mut message = String::new();

        // Document failed file reads
        for (index, file_read_error) in file_read_errors.iter().enumerate() {
            if index == 0 {
                message.push_str("Failed to read some some files:");
            }
            message.push_str(&format!("\n- {}.", file_read_error));
            if index == file_read_errors.len() - 1 {
                message.push_str(
                    "\nPerhaps some files were deleted, moved or changed since the last indexing.",
                );
                message.push_str(&format!("\nIf the missing context is important, use the `index_project` tool to re-index the project {} and try again.", input.project_path.to_string_lossy()));
            }
        }

        // Document next page
        if let Some(next_page) = next_page {
            message.push_str(&format!("\nThere are more results on page {} if more context is needed for the current task.", next_page));
        }

        // Document total results
        if total_results > 0 {
            message.push_str(&format!(
                "\nFound a total of {} references for the definition {} in the file {}.",
                total_results, input.definition_name, input.relative_file_path
            ));

            message.push_str(r#"
                Decision Framework:
                - If your current task is to find all references to a definition, you can stop here.
                - If your current task is to analyze the impact of a change, you can look at more information about the definitions referencing the requested symbol using the `get_references` tool again.
                - If you want to understand more context about the definition which references the requested symbol, you can use the `search_codebase_definitions` tool.
            "#);
        } else {
            message.push_str(&format!(
                "\nNo indexed references found for the definition {} in the file {}.",
                input.definition_name, input.relative_file_path
            ));

            message.push_str(r#"
                Decision Framework:
                - If you know for sure that the definition is referenced somewhere, you can use the `index_project` tool to re-index the project and try again.
                - If you know for sure that the definition is referenced somewhere, and the indexing is up to date, you can stop using the Knowledge Graph for getting references for the requested symbol.
            "#);
        }

        Some(message)
    }
}
