use std::path::Path;
use std::sync::Arc;

use database::querying::QueryingService;
use tokio::time::{Duration, timeout};

use crate::tools::file_reader_utils::read_file_chunks;
use crate::tools::get_references::input::GetReferencesToolInput;
use crate::tools::get_references::output::{
    GetReferencesToolItemInfoOutput, GetReferencesToolItemOutput, GetReferencesToolOutput,
    GetReferencesToolSummaryOutput,
};
use crate::tools::get_references::repository::GetReferencesRepository;
use database::graph::RelationshipTypeMapping;

const FILE_READ_TIMEOUT_SECONDS: u64 = 10;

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

        let mut has_more = false;
        let mut total_results = results.len() as u64;
        if input.limit == total_results {
            total_results = self.repository.count_references(input.clone())?;

            if total_results > input.limit + input.offset {
                has_more = true;
            }
        }

        if results.is_empty() {
            return Ok(GetReferencesToolOutput::empty());
        }

        // Prepare file chunks to read
        let project_path = input.project_path.to_string_lossy().to_string();
        let file_chunks: Vec<(String, usize, usize)> = results
            .iter()
            .map(|item| {
                let surrounding_lines = input.surrounding_lines as i64;

                let chunk_start_line =
                    (item.reference_start_line - surrounding_lines).max(item.definition_start_line);
                let chunk_end_line =
                    (item.reference_end_line + surrounding_lines).min(item.definition_end_line);

                let file_path = Path::new(&project_path)
                    .join(item.definition_primary_file_path.clone())
                    .to_string_lossy()
                    .to_string();

                (
                    file_path,
                    chunk_start_line as usize,
                    chunk_end_line as usize,
                )
            })
            .collect();

        // Read all files concurrently
        let file_contents = self.read_reference_chunks(file_chunks);

        // Build final results with content
        let references: Vec<GetReferencesToolItemOutput> = results
            .into_iter()
            .zip(file_contents)
            .map(|(item, content_result)| {
                let context = content_result
                    .ok()
                    .map(|c| c.trim().to_string())
                    .unwrap_or_default();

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

        let summary = GetReferencesToolSummaryOutput {
            total_found: total_results,
            total_returned: references.len() as u64 + input.offset,
            has_more,
        };

        Ok(GetReferencesToolOutput {
            references,
            summary,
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
}
