use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use database::querying::QueryingService;

use super::output::{FileBlock, ImportUsageOutput};
use crate::tools::file_reader_utils::read_file_chunks;

use super::constants::FILE_READ_TIMEOUT_SECONDS;
use super::input::ImportUsageInput;
use super::repository::{ImportHit, ImportUsageRepository, ReferenceHit};

type UsageEntry = (String, i32, i32, i32, String);
type UsagesByFile = BTreeMap<String, Vec<UsageEntry>>;

pub struct ImportUsageService {
    repository: ImportUsageRepository,
}

impl ImportUsageService {
    pub fn new(querying_service: Arc<dyn QueryingService>) -> Self {
        Self {
            repository: ImportUsageRepository::new(querying_service),
        }
    }

    pub fn analyze(&self, input: ImportUsageInput) -> Result<ImportUsageOutput, rmcp::ErrorData> {
        // Collect imports for all packages (exact import_path matching; handle language path case by normalizing to lower-case in DB side)
        let mut all_imports: Vec<ImportHit> = Vec::new();
        for p in &input.packages {
            let imports = self.repository.find_imports(
                input.database_path.clone(),
                vec![p.import_path.clone()],
                if p.relative_paths.is_empty() {
                    None
                } else {
                    Some(&p.relative_paths)
                },
            )?;
            all_imports.extend(imports);
        }

        // For references, dedupe (import_path, name) pairs then query
        let mut key_to_refs: HashMap<(String, String), Vec<ReferenceHit>> = HashMap::new();
        for ih in &all_imports {
            if ih.import_path.is_empty() {
                continue;
            }
            // allow empty name group to coalesce lookups by path-only
            let key = (ih.import_path.clone(), ih.name.clone());
            if key_to_refs.contains_key(&key) {
                continue;
            }
            let refs = self.repository.find_references_for_import(
                input.database_path.clone(),
                &key.0,
                &key.1,
            )?;
            key_to_refs.insert(key, refs);
        }

        // Read code blocks for references grouped in order, and group imports by file
        let mut ref_chunks = Vec::new();
        let mut ref_index_map = Vec::new();
        for ((_, _), hits) in key_to_refs.iter() {
            for r in hits {
                let start = (r.start_line as usize).max(1);
                let end = (r.end_line as usize).max(start);
                ref_chunks.push((
                    std::path::Path::new(&input.project_absolute_path)
                        .join(&r.file_path)
                        .to_string_lossy()
                        .to_string(),
                    start,
                    end,
                ));
                ref_index_map.push((
                    r.file_path.clone(),
                    r.start_line as usize,
                    r.end_line as usize,
                    r.fqn.clone(),
                ));
            }
        }

        let ref_contents = if ref_chunks.is_empty() {
            Vec::new()
        } else {
            // run async file reads within current thread via tokio handle similar to other tools
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                tokio::task::block_in_place(|| {
                    handle.block_on(async {
                        match tokio::time::timeout(
                            std::time::Duration::from_secs(FILE_READ_TIMEOUT_SECONDS),
                            read_file_chunks(ref_chunks),
                        )
                        .await
                        {
                            Ok(Ok(results)) => results,
                            _ => Vec::new(),
                        }
                    })
                })
            } else {
                let rt = tokio::runtime::Runtime::new().map_err(|e| {
                    rmcp::ErrorData::new(
                        rmcp::model::ErrorCode::INTERNAL_ERROR,
                        e.to_string(),
                        None,
                    )
                })?;
                rt.block_on(async {
                    match tokio::time::timeout(
                        std::time::Duration::from_secs(FILE_READ_TIMEOUT_SECONDS),
                        read_file_chunks(ref_chunks),
                    )
                    .await
                    {
                        Ok(Ok(results)) => results,
                        _ => Vec::new(),
                    }
                })
            }
        };

        // Build output files with imports and usages
        let mut files_output: Vec<FileBlock> = Vec::new();

        // Imports by file
        let mut imports_by_file: BTreeMap<String, Vec<ImportHit>> = BTreeMap::new();
        for ih in &all_imports {
            imports_by_file
                .entry(ih.file_path.clone())
                .or_default()
                .push(ih.clone());
        }

        // Usages grouped by file
        let mut content_idx = 0usize;
        let mut usages_by_file: UsagesByFile = BTreeMap::new();
        for ((_, _), hits) in key_to_refs.iter() {
            for r in hits {
                let snippet = ref_contents
                    .get(content_idx)
                    .and_then(|res| res.as_ref().ok())
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
                content_idx += 1;
                usages_by_file
                    .entry(r.file_path.clone())
                    .or_default()
                    .push((
                        r.fqn.clone(),
                        r.def_start_line as i32,
                        r.start_line as i32,
                        r.end_line as i32,
                        snippet,
                    ));
            }
        }

        // Collect and paginate files themselves
        let all_files_sorted: Vec<String> = imports_by_file
            .keys()
            .chain(usages_by_file.keys())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .cloned()
            .collect();
        let total_files = all_files_sorted.len();
        let start_index = ((input.page - 1) * input.page_size) as usize;
        let end_index = (start_index + input.page_size as usize).min(total_files);
        let has_more = end_index < total_files;

        for file in all_files_sorted[start_index..end_index].iter() {
            let mut imports_text = String::new();
            let mut usages_text = String::new();

            if let Some(imps) = imports_by_file.get(file) {
                let mut imps_sorted: Vec<ImportHit> = imps.clone();
                imps_sorted.sort_by_key(|d| (d.start_line, d.end_line));
                for d in imps_sorted.iter() {
                    let label = if d.import_path.is_empty() {
                        d.name.clone()
                    } else {
                        d.import_path.clone()
                    };
                    imports_text.push_str(&format!(
                        "import {} L{}-{}\n",
                        label, d.start_line, d.end_line
                    ));
                }
            }

            if let Some(entries) = usages_by_file.get(file) {
                let mut entries_sorted = entries.clone();
                entries_sorted
                    .sort_by_key(|(_, _def_start, ref_start, ref_end, _)| (*ref_start, *ref_end));
                for (fqn, def_start, ref_start, ref_end, snippet) in entries_sorted.into_iter() {
                    usages_text.push_str(&format!("usage {} L{}-{}\n", fqn, ref_start, ref_end));
                    if def_start > 0 && ref_start >= def_start {
                        usages_text.push_str("│ ...\n");
                    }
                    if !snippet.is_empty() {
                        usages_text.push_str("│ ");
                        usages_text.push_str(&snippet.replace('\n', "\n│ "));
                        usages_text.push('\n');
                    }
                    usages_text.push('\n');
                }
            }
            files_output.push(FileBlock {
                path: file.clone(),
                imports: vec![imports_text],
                usages: vec![usages_text],
            });
        }
        let next_page = if has_more { Some(input.page + 1) } else { None };
        let mut system_message = String::new();
        let summary = format!(
            "Returned {} file block(s). page={} page_size={}.{}",
            files_output.len(),
            input.page,
            input.page_size,
            if next_page.is_some() {
                " More results available via next-page."
            } else {
                ""
            }
        );
        system_message.push_str(&summary);

        Ok(ImportUsageOutput {
            files: files_output,
            next_page,
            system_message,
        })
    }
}
