use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use database::querying::QueryingService;
use tokio::time::{Duration, timeout};

use crate::tools::file_reader_utils::read_file_chunks;
use crate::tools::get_references::input::GetReferencesToolInput;
use crate::tools::get_references::output::{
    GetReferencesToolDefinitionOutput, GetReferencesToolOutput, GetReferencesToolReferenceOutput,
};
use crate::tools::get_references::repository::{
    CallEdge, DEFAULT_PAGE_SIZE, GetReferencesRepository,
};
use database::graph::RelationshipTypeMapping;

const FILE_READ_TIMEOUT_SECONDS: u64 = 10;
const SURROUNDING_LINES: i64 = 2;
const MAX_CALL_STACK_DEPTH: u8 = 2;

#[derive(Clone)]
struct DefinitionInfo {
    name: String,
    fqn: String,
    definition_type: String,
    primary_file_relative_path: String,
    start_line: i64,
    end_line: i64,
}

#[derive(Clone)]
struct TreeNode {
    label: String,
    children: Vec<TreeNode>,
}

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
            return Ok(GetReferencesToolOutput::empty(self.get_system_message(
                input,
                vec![],
                0,
                next_page,
            )));
        }

        // Group results by definition (the thing that references the target)
        let mut grouped_results: HashMap<String, Vec<_>> = HashMap::new();
        let mut definition_infos: HashMap<String, DefinitionInfo> = HashMap::new();
        for result in results {
            definition_infos
                .entry(result.definition_fqn.clone())
                .or_insert_with(|| DefinitionInfo {
                    name: result.definition_name.clone(),
                    fqn: result.definition_fqn.clone(),
                    definition_type: result.definition_type.clone(),
                    primary_file_relative_path: result
                        .definition_primary_file_relative_path
                        .clone(),
                    start_line: result.definition_start_line,
                    end_line: result.definition_end_line,
                });
            grouped_results
                .entry(result.definition_fqn.clone())
                .or_default()
                .push(result);
        }

        let call_stack_map = self.build_call_stacks(&definition_infos, &input)?;

        // Prepare file chunks to read for all references
        let mut file_chunks = Vec::new();
        let mut chunk_indices = Vec::new(); // Track which chunk belongs to which result
        let mut current_index = 0;

        for group in grouped_results.values() {
            for item in group {
                let absolute_path = input
                    .project_path
                    .join(&item.definition_primary_file_relative_path);
                let chunk_start_line =
                    (item.reference_start_line - SURROUNDING_LINES).max(item.definition_start_line);
                let chunk_end_line =
                    (item.reference_end_line + SURROUNDING_LINES).min(item.definition_end_line);

                file_chunks.push((
                    absolute_path.to_string_lossy().to_string(),
                    chunk_start_line as usize,
                    chunk_end_line as usize,
                ));
                chunk_indices.push(current_index);
                current_index += 1;
            }
        }
        let file_contents = self.read_reference_chunks(file_chunks);

        // Build final results with content
        let mut file_read_errors = Vec::new();
        let mut definitions = Vec::new();
        let mut content_index = 0;

        for (definition_fqn, group) in grouped_results {
            if group.is_empty() {
                continue;
            }

            let definition_info = match definition_infos.get(&definition_fqn) {
                Some(info) => info,
                None => continue,
            };

            let mut references = Vec::new();
            let relationship_mapping = RelationshipTypeMapping::new();
            let call_stack = call_stack_map
                .get(&definition_fqn)
                .cloned()
                .unwrap_or_default();

            for item in &group {
                let context = match file_contents.get(content_index) {
                    Some(Ok(content)) => content.trim().to_string(),
                    Some(Err(_)) => {
                        file_read_errors.push(item.definition_primary_file_relative_path.clone());
                        "".to_string()
                    }
                    None => {
                        file_read_errors.push(item.definition_primary_file_relative_path.clone());
                        "".to_string()
                    }
                };

                references.push(GetReferencesToolReferenceOutput {
                    reference_type: relationship_mapping
                        .get_type_name(item.reference_type)
                        .to_string(),
                    location: Self::format_location(
                        &item.definition_primary_file_relative_path,
                        item.reference_start_line,
                        item.reference_end_line,
                    ),
                    context,
                    call_stack: call_stack.clone(),
                });

                content_index += 1;
            }

            definitions.push(GetReferencesToolDefinitionOutput {
                name: definition_info.name.clone(),
                location: Self::format_location(
                    &definition_info.primary_file_relative_path,
                    definition_info.start_line,
                    definition_info.end_line,
                ),
                definition_type: definition_info.definition_type.clone(),
                fqn: definition_info.fqn.clone(),
                references,
            });
        }

        Ok(GetReferencesToolOutput {
            definitions,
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
    ) -> String {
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
                message.push_str(&format!("\nIf the missing context is important, use the `index_project` tool to re-index the project {} and try again.\n", input.project_path.to_string_lossy()));
            }
        }

        // Document next page
        if let Some(next_page) = next_page {
            message.push_str(&format!("There are more results on page {} if more context is needed for the current task.\n", next_page));
        }

        // Document total results
        if total_results > 0 {
            message.push_str(&format!(
                "Found a total of {} references for the definition {} in the file {}.\n",
                total_results, input.definition_name, input.relative_file_path
            ));

            message.push_str("\nDecision Framework:\n");
            message.push_str("  - If your current task is to find all references to a definition, you can stop here.\n");
            message.push_str("  - If you're analyzing how a change might affect the codebase, use the `get_references` tool again to examine what references the symbols that point to your target definition.\n");
            message.push_str("  - If you need more background about a definition that references your target symbol, use the `search_codebase_definitions` tool to explore further.\n");
        } else {
            message.push_str(&format!(
                "No indexed references found for the definition {} in the file {}.\n",
                input.definition_name, input.relative_file_path
            ));

            message.push_str("\nDecision Framework:\n");
            message.push_str("  - If you know for sure that the definition is referenced somewhere, you can use the `index_project` tool to re-index the project and try again.\n");
            message.push_str("  - If you know for sure that the definition is referenced somewhere, and the indexing is up to date, you can stop using the Knowledge Graph for getting references for the requested symbol.\n");
        }

        message
    }

    fn build_call_stacks(
        &self,
        definition_infos: &HashMap<String, DefinitionInfo>,
        input: &GetReferencesToolInput,
    ) -> Result<HashMap<String, String>, rmcp::ErrorData> {
        if definition_infos.is_empty() {
            return Ok(HashMap::new());
        }

        let mut call_edges_by_callee: HashMap<String, Vec<CallEdge>> = HashMap::new();

        let definition_fqns: Vec<String> = definition_infos.keys().cloned().collect();
        let direct_edges = self
            .repository
            .query_call_edges(input.database_path.clone(), &definition_fqns)?;

        let mut level_one_callers: HashSet<String> = HashSet::new();
        for edge in direct_edges {
            level_one_callers.insert(edge.caller_fqn.clone());
            Self::insert_edge(&mut call_edges_by_callee, edge);
        }

        if !level_one_callers.is_empty() {
            let level_two_targets: Vec<String> = level_one_callers.iter().cloned().collect();
            let secondary_edges = self
                .repository
                .query_call_edges(input.database_path.clone(), &level_two_targets)?;

            for edge in secondary_edges {
                Self::insert_edge(&mut call_edges_by_callee, edge);
            }
        }

        let mut call_stack_map = HashMap::new();
        for (fqn, info) in definition_infos {
            let mut root = TreeNode {
                label: Self::format_definition_label(
                    &info.fqn,
                    &info.primary_file_relative_path,
                    info.start_line,
                    info.end_line,
                ),
                children: Vec::new(),
            };

            if let Some(edges) = call_edges_by_callee.get(fqn) {
                let mut sorted_edges = edges.clone();
                sorted_edges.sort_by(Self::call_edge_cmp);

                for edge in sorted_edges {
                    if edge.caller_fqn == *fqn {
                        continue;
                    }
                    let mut visited = HashSet::new();
                    visited.insert(fqn.clone());
                    let child =
                        Self::build_tree_node(edge.clone(), &call_edges_by_callee, visited, 2);
                    root.children.push(child);
                }
            }

            let ascii = Self::render_ascii_tree(&root);
            call_stack_map.insert(fqn.clone(), ascii);
        }

        Ok(call_stack_map)
    }

    fn insert_edge(map: &mut HashMap<String, Vec<CallEdge>>, edge: CallEdge) {
        if edge.caller_fqn == edge.callee_fqn {
            return;
        }

        let entry = map.entry(edge.callee_fqn.clone()).or_default();
        let is_duplicate = entry.iter().any(|existing| {
            existing.caller_fqn == edge.caller_fqn
                && existing.call_start_line == edge.call_start_line
                && existing.call_end_line == edge.call_end_line
        });
        if !is_duplicate {
            entry.push(edge);
        }
    }

    fn build_tree_node(
        edge: CallEdge,
        call_edges_by_callee: &HashMap<String, Vec<CallEdge>>,
        mut visited: HashSet<String>,
        depth: u8,
    ) -> TreeNode {
        let label = Self::format_call_label(&edge);
        let mut node = TreeNode {
            label,
            children: Vec::new(),
        };

        if depth >= MAX_CALL_STACK_DEPTH {
            return node;
        }

        if !visited.insert(edge.caller_fqn.clone()) {
            return node;
        }

        if let Some(edges) = call_edges_by_callee.get(&edge.caller_fqn) {
            let mut sorted_edges = edges.clone();
            sorted_edges.sort_by(Self::call_edge_cmp);

            for next_edge in sorted_edges {
                if visited.contains(&next_edge.caller_fqn) {
                    continue;
                }
                let child = Self::build_tree_node(
                    next_edge.clone(),
                    call_edges_by_callee,
                    visited.clone(),
                    depth + 1,
                );
                node.children.push(child);
            }
        }

        node
    }

    fn call_edge_cmp(a: &CallEdge, b: &CallEdge) -> std::cmp::Ordering {
        let a_line = a.call_start_line.unwrap_or(i64::MAX);
        let b_line = b.call_start_line.unwrap_or(i64::MAX);
        a_line
            .cmp(&b_line)
            .then_with(|| a.caller_fqn.cmp(&b.caller_fqn))
            .then_with(|| a.call_end_line.cmp(&b.call_end_line))
    }

    fn format_definition_label(
        fqn: &str,
        file_path: &str,
        start_line: i64,
        end_line: i64,
    ) -> String {
        format!(
            "{} [{}]",
            fqn,
            Self::format_location(file_path, start_line, end_line)
        )
    }

    fn format_call_label(edge: &CallEdge) -> String {
        format!("{} [{}]", edge.caller_fqn, Self::format_call_location(edge))
    }

    fn format_call_location(edge: &CallEdge) -> String {
        let start_line = edge.call_start_line.unwrap_or(edge.caller_start_line);
        let end_line = edge.call_end_line.unwrap_or(edge.caller_end_line);
        Self::format_location(
            &edge.caller_primary_file_relative_path,
            start_line,
            end_line,
        )
    }

    fn format_location(file_path: &str, start_line: i64, end_line: i64) -> String {
        if start_line == end_line {
            format!("{}:L{}", file_path, start_line)
        } else {
            format!("{}:L{}-{}", file_path, start_line, end_line)
        }
    }

    fn render_ascii_tree(root: &TreeNode) -> String {
        let mut lines = vec![root.label.clone()];
        Self::render_ascii_children(&root.children, "", &mut lines);
        lines.join("\n")
    }

    fn render_ascii_children(children: &[TreeNode], prefix: &str, lines: &mut Vec<String>) {
        for (index, child) in children.iter().enumerate() {
            let is_last = index == children.len() - 1;
            let branch = if is_last { "└─ " } else { "├─ " };
            lines.push(format!("{}{}{}", prefix, branch, child.label));
            let new_prefix = if is_last {
                format!("{}   ", prefix)
            } else {
                format!("{}│  ", prefix)
            };
            Self::render_ascii_children(&child.children, &new_prefix, lines);
        }
    }
}
