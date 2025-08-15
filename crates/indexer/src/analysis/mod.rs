pub mod files;
pub mod languages;
pub mod types;

use crate::analysis::types::{
    DefinitionImportedSymbolRelationship, DefinitionNode, DefinitionRelationship, DirectoryNode,
    DirectoryRelationship, FileDefinitionRelationship, FileImportedSymbolRelationship, FileNode,
    FqnType, GraphData, ImportedSymbolNode,
};
use crate::parsing::processor::FileProcessingResult;
use crate::parsing::processor::References;
use database::graph::RelationshipType;
use parser_core::parser::SupportedLanguage;
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

// Re-export the sub-module functionality
pub use files::FileSystemAnalyzer;
pub use languages::csharp::CSharpAnalyzer;
pub use languages::java::JavaAnalyzer;
pub use languages::kotlin::KotlinAnalyzer;
pub use languages::python::PythonAnalyzer;
pub use languages::ruby::RubyAnalyzer;
pub use languages::rust::RustAnalyzer;
pub use languages::typescript::TypeScriptAnalyzer;

/// Analysis service that orchestrates the transformation of parsing results into graph data
pub struct AnalysisService {
    repository_name: String,
    repository_path: String,
    filesystem_analyzer: FileSystemAnalyzer,
    ruby_analyzer: RubyAnalyzer,
    python_analyzer: PythonAnalyzer,
    kotlin_analyzer: KotlinAnalyzer,
    java_analyzer: JavaAnalyzer,
    csharp_analyzer: CSharpAnalyzer,
    typescript_analyzer: TypeScriptAnalyzer,
    rust_analyzer: RustAnalyzer,
}

impl AnalysisService {
    /// Create a new analysis service
    pub fn new(repository_name: String, repository_path: String) -> Self {
        let filesystem_analyzer =
            FileSystemAnalyzer::new(repository_name.clone(), repository_path.clone());
        let ruby_analyzer = RubyAnalyzer::new();
        let python_analyzer = PythonAnalyzer::new();
        let kotlin_analyzer = KotlinAnalyzer::new();
        let java_analyzer = JavaAnalyzer::new();
        let csharp_analyzer = CSharpAnalyzer::new();
        let typescript_analyzer = TypeScriptAnalyzer::new();
        let rust_analyzer = RustAnalyzer::new();

        Self {
            repository_name,
            repository_path,
            filesystem_analyzer,
            ruby_analyzer,
            python_analyzer,
            kotlin_analyzer,
            java_analyzer,
            csharp_analyzer,
            typescript_analyzer,
            rust_analyzer,
        }
    }

    /// Analyze file processing results and transform them into graph data
    pub fn analyze_results(
        &mut self,
        file_results: &Vec<FileProcessingResult>,
    ) -> Result<GraphData, String> {
        let start_time = Instant::now();
        log::info!(
            "Starting analysis of {} file results for repository '{}' at '{}'",
            file_results.len(),
            self.repository_name,
            self.repository_path
        );

        let mut definition_nodes: Vec<DefinitionNode> = Vec::new();
        let mut imported_symbol_nodes: Vec<ImportedSymbolNode> = Vec::new();
        let mut directory_nodes: Vec<DirectoryNode> = Vec::new();
        let mut file_nodes: Vec<FileNode> = Vec::new();
        let mut directory_relationships: Vec<DirectoryRelationship> = Vec::new();
        let mut file_definition_relationships: Vec<FileDefinitionRelationship> = Vec::new();
        let mut file_imported_symbol_relationships: Vec<FileImportedSymbolRelationship> =
            Vec::new();
        let mut definition_relationships: Vec<DefinitionRelationship> = Vec::new();

        let mut definition_imported_symbol_relationships: Vec<
            DefinitionImportedSymbolRelationship,
        > = Vec::new();

        // TODO: Deprecate these. Can make directory_nodes and directory_relationships HashMaps.
        let mut created_directories = HashSet::new();
        let mut created_dir_relationships = HashSet::new();

        let results_by_language = self.group_results_by_language(file_results);
        for (language, results) in results_by_language {
            let mut definition_map = HashMap::new(); // (fqn_str, file_path) -> (node, fqn)
            let mut imported_symbol_map = HashMap::new(); // (fqn_str, file_path) -> [node, ...]

            // Initialize Ruby resolver with capacity estimates for this language
            if language == SupportedLanguage::Ruby && !results.is_empty() {
                let estimated_definitions = results.len() * 5; // Estimate 5 definitions per file
                let estimated_scopes = results.len() * 10; // Estimate 10 scopes per file
                self.ruby_analyzer
                    .initialize_resolver(estimated_definitions, estimated_scopes);
            }

            for file_result in &results {
                self.extract_file_system_entities(
                    file_result,
                    &mut file_nodes,
                    &mut directory_nodes,
                    &mut directory_relationships,
                    &mut created_directories,
                    &mut created_dir_relationships,
                );
                self.extract_language_entities(
                    file_result,
                    &mut definition_map,
                    &mut imported_symbol_map,
                    &mut definition_relationships,
                    &mut file_definition_relationships,
                    &mut file_imported_symbol_relationships,
                );
            }

            self.add_nodes(
                &definition_map,
                &imported_symbol_map,
                &mut definition_nodes,
                &mut imported_symbol_nodes,
            );
            // Process references for Ruby using the new expression resolver
            if language == SupportedLanguage::Ruby {
                for file_result in &results {
                    if let Some(references) = &file_result.references {
                        let relative_path = self
                            .filesystem_analyzer
                            .get_relative_path(&file_result.file_path);
                        self.ruby_analyzer.process_references(
                            references,
                            &relative_path,
                            &mut definition_relationships,
                        );
                    }
                }
            }

            self.add_relationships(
                language,
                definition_map,
                imported_symbol_map,
                &mut definition_relationships,
                &mut definition_imported_symbol_relationships,
            );
        }

        let analysis_time = start_time.elapsed();
        log::info!(
            "Analysis completed in {:?}: {} directories, {} files, {} definitions ({} total locations), {} imported symbols ({} total locations), {} total relationships",
            analysis_time,
            directory_nodes.len(),
            file_nodes.len(),
            definition_nodes.len(),
            definition_nodes.iter().map(|_d| 1).sum::<usize>(),
            imported_symbol_nodes.len(),
            imported_symbol_nodes.iter().map(|_i| 1).sum::<usize>(),
            directory_relationships.len()
                + file_definition_relationships.len()
                + file_imported_symbol_relationships.len()
                + definition_relationships.len()
                + definition_imported_symbol_relationships.len()
        );

        Ok(GraphData {
            directory_nodes,
            file_nodes,
            definition_nodes,
            imported_symbol_nodes,
            directory_relationships,
            file_imported_symbol_relationships,
            file_definition_relationships,
            definition_relationships,
            definition_imported_symbol_relationships,
        })
    }

    fn group_results_by_language<'a>(
        &self,
        file_results: &'a Vec<FileProcessingResult>,
    ) -> HashMap<SupportedLanguage, Vec<&'a FileProcessingResult>> {
        let mut results_by_language = HashMap::new();

        for file_result in file_results {
            results_by_language
                .entry(file_result.language)
                .or_insert_with(Vec::new)
                .push(file_result);
        }
        results_by_language
    }

    fn extract_file_system_entities(
        &self,
        file_result: &FileProcessingResult,
        file_nodes: &mut Vec<FileNode>,
        directory_nodes: &mut Vec<DirectoryNode>,
        directory_relationships: &mut Vec<DirectoryRelationship>,
        created_directories: &mut HashSet<String>,
        created_dir_relationships: &mut HashSet<(String, String)>,
    ) {
        // Create directory nodes and relationships for this file's path
        self.filesystem_analyzer.create_directory_hierarchy(
            &file_result.file_path,
            directory_nodes,
            directory_relationships,
            created_directories,
            created_dir_relationships,
        );

        // Create file node
        let file_node = self.filesystem_analyzer.create_file_node(file_result);

        // Store the relative path before moving file_node
        let relative_file_path = file_node.path.clone();

        // Create directory-to-file relationship using the same relative path as the FileNode
        if let Some(parent_dir) = self
            .filesystem_analyzer
            .get_parent_directory(&file_result.file_path)
        {
            directory_relationships.push(DirectoryRelationship {
                from_path: parent_dir,
                to_path: relative_file_path.clone(),
                relationship_type: RelationshipType::DirContainsFile,
            });
        }
        file_nodes.push(file_node);
    }

    fn extract_language_entities(
        &mut self,
        file_result: &FileProcessingResult,
        definition_map: &mut HashMap<(String, String), (DefinitionNode, FqnType)>,
        imported_symbol_map: &mut HashMap<(String, String), Vec<ImportedSymbolNode>>,
        definition_relationships: &mut Vec<DefinitionRelationship>,
        file_definition_relationships: &mut Vec<FileDefinitionRelationship>,
        file_imported_symbol_relationships: &mut Vec<FileImportedSymbolRelationship>,
    ) {
        let relative_path = self
            .filesystem_analyzer
            .get_relative_path(&file_result.file_path);
        match file_result.language {
            SupportedLanguage::Ruby => {
                let _ = self.ruby_analyzer.process_definitions(
                    file_result,
                    &relative_path,
                    definition_map,
                    file_definition_relationships,
                );
            }
            SupportedLanguage::Python => {
                self.python_analyzer.process_definitions(
                    file_result,
                    &relative_path,
                    definition_map,
                    file_definition_relationships,
                );
                self.python_analyzer.process_imports(
                    file_result,
                    &relative_path,
                    imported_symbol_map,
                    file_imported_symbol_relationships,
                );
            }
            SupportedLanguage::Kotlin => {
                self.kotlin_analyzer.process_definitions(
                    file_result,
                    &relative_path,
                    definition_map,
                    file_definition_relationships,
                );
                self.kotlin_analyzer.process_imports(
                    file_result,
                    &relative_path,
                    imported_symbol_map,
                    file_imported_symbol_relationships,
                );
                self.kotlin_analyzer.process_references(
                    &file_result.references,
                    &relative_path,
                    definition_map,
                    definition_relationships,
                );
            }
            SupportedLanguage::Java => {
                self.java_analyzer.process_definitions(
                    file_result,
                    &relative_path,
                    definition_map,
                    file_definition_relationships,
                );
                self.java_analyzer.process_imports(
                    file_result,
                    &relative_path,
                    imported_symbol_map,
                    file_imported_symbol_relationships,
                );
            }
            SupportedLanguage::CSharp => {
                self.csharp_analyzer.process_definitions(
                    file_result,
                    &relative_path,
                    definition_map,
                    file_definition_relationships,
                );
                self.csharp_analyzer.process_imports(
                    file_result,
                    &relative_path,
                    imported_symbol_map,
                    file_imported_symbol_relationships,
                );
            }
            SupportedLanguage::TypeScript => {
                self.typescript_analyzer.process_definitions(
                    file_result,
                    &relative_path,
                    definition_map,
                    file_definition_relationships,
                );
                self.typescript_analyzer.process_imports(
                    file_result,
                    &relative_path,
                    imported_symbol_map,
                    file_imported_symbol_relationships,
                );
                self.typescript_analyzer.process_references(
                    file_result,
                    &relative_path,
                    definition_relationships,
                    file_definition_relationships,
                );
            }
            SupportedLanguage::Rust => {
                self.rust_analyzer.process_definitions(
                    file_result,
                    &relative_path,
                    definition_map,
                    file_definition_relationships,
                );
                self.rust_analyzer.process_imports(
                    file_result,
                    &relative_path,
                    imported_symbol_map,
                    file_imported_symbol_relationships,
                );
            }
        }
    }

    fn add_nodes(
        &self,
        definition_map: &HashMap<(String, String), (DefinitionNode, FqnType)>,
        imported_symbol_map: &HashMap<(String, String), Vec<ImportedSymbolNode>>,
        definition_nodes: &mut Vec<DefinitionNode>,
        imported_symbol_nodes: &mut Vec<ImportedSymbolNode>,
    ) {
        // Add definition nodes
        let unrolled_definitions: Vec<DefinitionNode> = definition_map
            .values()
            .map(|(def_node, _)| def_node.clone())
            .collect();
        definition_nodes.extend(unrolled_definitions);

        // Add imported symbol nodes
        imported_symbol_nodes.extend(
            imported_symbol_map
                .values()
                .flatten()
                .cloned()
                .collect::<Vec<_>>(),
        );
    }

    fn add_relationships(
        &self,
        language: SupportedLanguage,
        definition_map: HashMap<(String, String), (DefinitionNode, FqnType)>,
        imported_symbol_map: HashMap<(String, String), Vec<ImportedSymbolNode>>,
        definition_relationships: &mut Vec<DefinitionRelationship>,
        definition_imported_symbol_relationships: &mut Vec<DefinitionImportedSymbolRelationship>,
    ) {
        match language {
            SupportedLanguage::Ruby => {
                self.ruby_analyzer
                    .add_definition_relationships(&definition_map, definition_relationships);
            }
            SupportedLanguage::Python => {
                self.python_analyzer.add_definition_relationships(
                    &definition_map,
                    &imported_symbol_map,
                    definition_relationships,
                    definition_imported_symbol_relationships,
                );
            }
            SupportedLanguage::Kotlin => {
                self.kotlin_analyzer
                    .add_definition_relationships(&definition_map, definition_relationships);
            }
            SupportedLanguage::Java => {
                self.java_analyzer
                    .add_definition_relationships(&definition_map, definition_relationships);
            }
            SupportedLanguage::CSharp => {
                self.csharp_analyzer
                    .add_definition_relationships(&definition_map, definition_relationships);
            }
            SupportedLanguage::TypeScript => {
                self.typescript_analyzer.add_definition_relationships(
                    &definition_map,
                    &imported_symbol_map,
                    definition_relationships,
                    definition_imported_symbol_relationships,
                );
            }
            SupportedLanguage::Rust => {
                self.rust_analyzer.add_definition_relationships(
                    &definition_map,
                    &imported_symbol_map,
                    definition_relationships,
                    definition_imported_symbol_relationships,
                );
            }
        }
    }
}

/// Streaming analysis service that incrementally consumes file results and builds graph data
pub struct StreamingAnalysisService {
    repository_name: String,
    repository_path: String,

    filesystem_analyzer: FileSystemAnalyzer,
    ruby_analyzer: RubyAnalyzer,
    python_analyzer: PythonAnalyzer,
    kotlin_analyzer: KotlinAnalyzer,
    java_analyzer: JavaAnalyzer,
    csharp_analyzer: CSharpAnalyzer,
    typescript_analyzer: TypeScriptAnalyzer,
    rust_analyzer: RustAnalyzer,

    // Accumulated graph data
    directory_nodes: Vec<DirectoryNode>,
    file_nodes: Vec<FileNode>,
    definition_nodes: Vec<DefinitionNode>,
    imported_symbol_nodes: Vec<ImportedSymbolNode>,
    directory_relationships: Vec<DirectoryRelationship>,
    file_definition_relationships: Vec<FileDefinitionRelationship>,
    file_imported_symbol_relationships: Vec<FileImportedSymbolRelationship>,
    definition_relationships: Vec<DefinitionRelationship>,
    definition_imported_symbol_relationships: Vec<DefinitionImportedSymbolRelationship>,

    // De-dup helpers
    created_directories: std::collections::HashSet<String>,
    created_dir_relationships: std::collections::HashSet<(String, String)>,

    // Per-language aggregation state
    per_language: std::collections::HashMap<SupportedLanguage, LanguageAggregation>,
}

struct LanguageAggregation {
    definition_map: HashMap<(String, String), (DefinitionNode, FqnType)>,
    imported_symbol_map: HashMap<(String, String), Vec<ImportedSymbolNode>>,
    // For languages that need second-pass reference processing (Ruby)
    pending_references: Vec<(String, References)>, // (relative_path, references)
}

impl LanguageAggregation {
    fn new() -> Self {
        Self {
            definition_map: HashMap::new(),
            imported_symbol_map: HashMap::new(),
            pending_references: Vec::new(),
        }
    }
}

impl StreamingAnalysisService {
    pub fn new(repository_name: String, repository_path: String) -> Self {
        let filesystem_analyzer =
            FileSystemAnalyzer::new(repository_name.clone(), repository_path.clone());
        Self {
            repository_name,
            repository_path,
            filesystem_analyzer,
            ruby_analyzer: RubyAnalyzer::new(),
            python_analyzer: PythonAnalyzer::new(),
            kotlin_analyzer: KotlinAnalyzer::new(),
            java_analyzer: JavaAnalyzer::new(),
            csharp_analyzer: CSharpAnalyzer::new(),
            typescript_analyzer: TypeScriptAnalyzer::new(),
            rust_analyzer: RustAnalyzer::new(),
            directory_nodes: Vec::new(),
            file_nodes: Vec::new(),
            definition_nodes: Vec::new(),
            imported_symbol_nodes: Vec::new(),
            directory_relationships: Vec::new(),
            file_definition_relationships: Vec::new(),
            file_imported_symbol_relationships: Vec::new(),
            definition_relationships: Vec::new(),
            definition_imported_symbol_relationships: Vec::new(),
            created_directories: std::collections::HashSet::new(),
            created_dir_relationships: std::collections::HashSet::new(),
            per_language: std::collections::HashMap::new(),
        }
    }

    fn lang_mut(&mut self, language: SupportedLanguage) -> &mut LanguageAggregation {
        self.per_language
            .entry(language)
            .or_insert_with(LanguageAggregation::new)
    }

    pub fn on_file_result(&mut self, file_result: &FileProcessingResult) {
        // Filesystem entities and relationships
        Self::extract_file_system_entities_for(
            &self.filesystem_analyzer,
            file_result,
            &mut self.file_nodes,
            &mut self.directory_nodes,
            &mut self.directory_relationships,
            &mut self.created_directories,
            &mut self.created_dir_relationships,
        );

        // Language-specific processing
        let relative_path = self
            .filesystem_analyzer
            .get_relative_path(&file_result.file_path);

        match file_result.language {
            SupportedLanguage::Ruby => {
                let mut local_def_map: HashMap<(String, String), (DefinitionNode, FqnType)> =
                    HashMap::new();
                let mut tmp_file_def_rels: Vec<FileDefinitionRelationship> = Vec::new();
                let _ = self.ruby_analyzer.process_definitions(
                    file_result,
                    &relative_path,
                    &mut local_def_map,
                    &mut tmp_file_def_rels,
                );
                // merge
                {
                    let lang_state = self.lang_mut(file_result.language);
                    lang_state.definition_map.extend(local_def_map);
                    if let Some(refs) = &file_result.references {
                        lang_state
                            .pending_references
                            .push((relative_path.clone(), refs.clone()));
                    }
                }
                self.file_definition_relationships.extend(tmp_file_def_rels);
            }
            SupportedLanguage::Python => {
                let mut local_def_map: HashMap<(String, String), (DefinitionNode, FqnType)> =
                    HashMap::new();
                let mut local_import_map: HashMap<(String, String), Vec<ImportedSymbolNode>> =
                    HashMap::new();
                let mut tmp_file_def_rels: Vec<FileDefinitionRelationship> = Vec::new();
                let mut tmp_file_import_rels: Vec<FileImportedSymbolRelationship> = Vec::new();
                self.python_analyzer.process_definitions(
                    file_result,
                    &relative_path,
                    &mut local_def_map,
                    &mut tmp_file_def_rels,
                );
                self.python_analyzer.process_imports(
                    file_result,
                    &relative_path,
                    &mut local_import_map,
                    &mut tmp_file_import_rels,
                );
                {
                    let lang_state = self.lang_mut(file_result.language);
                    lang_state.definition_map.extend(local_def_map);
                    for (k, v) in local_import_map {
                        lang_state.imported_symbol_map.entry(k).or_default().extend(v);
                    }
                }
                self.file_definition_relationships.extend(tmp_file_def_rels);
                self.file_imported_symbol_relationships.extend(tmp_file_import_rels);
            }
            SupportedLanguage::Kotlin => {
                let mut local_def_map: HashMap<(String, String), (DefinitionNode, FqnType)> =
                    HashMap::new();
                let mut local_import_map: HashMap<(String, String), Vec<ImportedSymbolNode>> =
                    HashMap::new();
                let mut tmp_file_def_rels: Vec<FileDefinitionRelationship> = Vec::new();
                let mut tmp_file_import_rels: Vec<FileImportedSymbolRelationship> = Vec::new();
                self.kotlin_analyzer.process_definitions(
                    file_result,
                    &relative_path,
                    &mut local_def_map,
                    &mut tmp_file_def_rels,
                );
                self.kotlin_analyzer.process_imports(
                    file_result,
                    &relative_path,
                    &mut local_import_map,
                    &mut tmp_file_import_rels,
                );
                {
                    let lang_state = self.lang_mut(file_result.language);
                    lang_state.definition_map.extend(local_def_map);
                    for (k, v) in local_import_map {
                        lang_state.imported_symbol_map.entry(k).or_default().extend(v);
                    }
                    if let Some(refs) = &file_result.references {
                        lang_state
                            .pending_references
                            .push((relative_path.clone(), refs.clone()));
                    }
                }
                self.file_definition_relationships.extend(tmp_file_def_rels);
                self.file_imported_symbol_relationships.extend(tmp_file_import_rels);
            }
            SupportedLanguage::Java => {
                let mut local_def_map: HashMap<(String, String), (DefinitionNode, FqnType)> =
                    HashMap::new();
                let mut local_import_map: HashMap<(String, String), Vec<ImportedSymbolNode>> =
                    HashMap::new();
                let mut tmp_file_def_rels: Vec<FileDefinitionRelationship> = Vec::new();
                let mut tmp_file_import_rels: Vec<FileImportedSymbolRelationship> = Vec::new();
                self.java_analyzer.process_definitions(
                    file_result,
                    &relative_path,
                    &mut local_def_map,
                    &mut tmp_file_def_rels,
                );
                self.java_analyzer.process_imports(
                    file_result,
                    &relative_path,
                    &mut local_import_map,
                    &mut tmp_file_import_rels,
                );
                {
                    let lang_state = self.lang_mut(file_result.language);
                    lang_state.definition_map.extend(local_def_map);
                    for (k, v) in local_import_map {
                        lang_state.imported_symbol_map.entry(k).or_default().extend(v);
                    }
                }
                self.file_definition_relationships.extend(tmp_file_def_rels);
                self.file_imported_symbol_relationships.extend(tmp_file_import_rels);
            }
            SupportedLanguage::CSharp => {
                let mut local_def_map: HashMap<(String, String), (DefinitionNode, FqnType)> =
                    HashMap::new();
                let mut local_import_map: HashMap<(String, String), Vec<ImportedSymbolNode>> =
                    HashMap::new();
                let mut tmp_file_def_rels: Vec<FileDefinitionRelationship> = Vec::new();
                let mut tmp_file_import_rels: Vec<FileImportedSymbolRelationship> = Vec::new();
                self.csharp_analyzer.process_definitions(
                    file_result,
                    &relative_path,
                    &mut local_def_map,
                    &mut tmp_file_def_rels,
                );
                self.csharp_analyzer.process_imports(
                    file_result,
                    &relative_path,
                    &mut local_import_map,
                    &mut tmp_file_import_rels,
                );
                {
                    let lang_state = self.lang_mut(file_result.language);
                    lang_state.definition_map.extend(local_def_map);
                    for (k, v) in local_import_map {
                        lang_state.imported_symbol_map.entry(k).or_default().extend(v);
                    }
                }
                self.file_definition_relationships.extend(tmp_file_def_rels);
                self.file_imported_symbol_relationships.extend(tmp_file_import_rels);
            }
            SupportedLanguage::TypeScript => {
                let mut local_def_map: HashMap<(String, String), (DefinitionNode, FqnType)> =
                    HashMap::new();
                let mut local_import_map: HashMap<(String, String), Vec<ImportedSymbolNode>> =
                    HashMap::new();
                let mut tmp_file_def_rels: Vec<FileDefinitionRelationship> = Vec::new();
                let mut tmp_file_import_rels: Vec<FileImportedSymbolRelationship> = Vec::new();
                let mut tmp_def_rels: Vec<DefinitionRelationship> = Vec::new();
                self.typescript_analyzer.process_definitions(
                    file_result,
                    &relative_path,
                    &mut local_def_map,
                    &mut tmp_file_def_rels,
                );
                self.typescript_analyzer.process_imports(
                    file_result,
                    &relative_path,
                    &mut local_import_map,
                    &mut tmp_file_import_rels,
                );
                self.typescript_analyzer.process_references(
                    file_result,
                    &relative_path,
                    &mut tmp_def_rels,
                    &mut tmp_file_def_rels,
                );
                {
                    let lang_state = self.lang_mut(file_result.language);
                    lang_state.definition_map.extend(local_def_map);
                    for (k, v) in local_import_map {
                        lang_state.imported_symbol_map.entry(k).or_default().extend(v);
                    }
                }
                self.file_definition_relationships.extend(tmp_file_def_rels);
                self.file_imported_symbol_relationships.extend(tmp_file_import_rels);
                self.definition_relationships.extend(tmp_def_rels);
            }
            SupportedLanguage::Rust => {
                let mut local_def_map: HashMap<(String, String), (DefinitionNode, FqnType)> =
                    HashMap::new();
                let mut local_import_map: HashMap<(String, String), Vec<ImportedSymbolNode>> =
                    HashMap::new();
                let mut tmp_file_def_rels: Vec<FileDefinitionRelationship> = Vec::new();
                let mut tmp_file_import_rels: Vec<FileImportedSymbolRelationship> = Vec::new();
                self.rust_analyzer.process_definitions(
                    file_result,
                    &relative_path,
                    &mut local_def_map,
                    &mut tmp_file_def_rels,
                );
                self.rust_analyzer.process_imports(
                    file_result,
                    &relative_path,
                    &mut local_import_map,
                    &mut tmp_file_import_rels,
                );
                {
                    let lang_state = self.lang_mut(file_result.language);
                    lang_state.definition_map.extend(local_def_map);
                    for (k, v) in local_import_map {
                        lang_state.imported_symbol_map.entry(k).or_default().extend(v);
                    }
                }
                self.file_definition_relationships.extend(tmp_file_def_rels);
                self.file_imported_symbol_relationships.extend(tmp_file_import_rels);
            }
        }
    }

    pub fn finalize(mut self) -> GraphData {
        // Post-processing for languages with reference passes
        if let Some(lang_state) = self.per_language.get_mut(&SupportedLanguage::Ruby) {
            if !lang_state.definition_map.is_empty() {
                let estimated_definitions = lang_state.definition_map.len();
                let estimated_scopes = estimated_definitions * 2;
                self.ruby_analyzer
                    .initialize_resolver(estimated_definitions, estimated_scopes);
                self
                    .ruby_analyzer
                    .seed_resolver_from_definition_map(&lang_state.definition_map);
            }
            for (relative_path, references) in lang_state.pending_references.drain(..) {
                self.ruby_analyzer.process_references(
                    &references,
                    &relative_path,
                    &mut self.definition_relationships,
                );
            }
        }
        if let Some(lang_state) = self.per_language.get_mut(&SupportedLanguage::Kotlin) {
            for (relative_path, references) in lang_state.pending_references.drain(..) {
                self.kotlin_analyzer.process_references(
                    &Some(references),
                    &relative_path,
                    &lang_state.definition_map,
                    &mut self.definition_relationships,
                );
            }
        }
        if let Some(lang_state) = self.per_language.get_mut(&SupportedLanguage::TypeScript) {
            for (relative_path, references) in lang_state.pending_references.drain(..) {
                // TypeScript analyzer API operates on FileProcessingResult; we approximate by
                // creating file-level relationships only when target was resolved; that's handled
                // inside process_references when called during on_file_result. We skip here.
                // Pending kept for symmetry; no-op.
                let _ = (relative_path, references);
            }
        }

        // Add nodes and relationships consolidated by language
        for (language, lang_state) in self.per_language.into_iter() {
            // Nodes
            let unrolled_definitions: Vec<DefinitionNode> = lang_state
                .definition_map
                .values()
                .map(|(def_node, _)| def_node.clone())
                .collect();
            self.definition_nodes.extend(unrolled_definitions);

            self.imported_symbol_nodes.extend(
                lang_state
                    .imported_symbol_map
                    .values()
                    .flatten()
                    .cloned()
                    .collect::<Vec<_>>(),
            );

            // Definition relationships
            match language {
                SupportedLanguage::Ruby => {
                    self.ruby_analyzer.add_definition_relationships(
                        &lang_state.definition_map,
                        &mut self.definition_relationships,
                    );
                }
                SupportedLanguage::Python => {
                    self.python_analyzer.add_definition_relationships(
                        &lang_state.definition_map,
                        &lang_state.imported_symbol_map,
                        &mut self.definition_relationships,
                        &mut self.definition_imported_symbol_relationships,
                    );
                }
                SupportedLanguage::Kotlin => {
                    self.kotlin_analyzer.add_definition_relationships(
                        &lang_state.definition_map,
                        &mut self.definition_relationships,
                    );
                }
                SupportedLanguage::Java => {
                    self.java_analyzer.add_definition_relationships(
                        &lang_state.definition_map,
                        &mut self.definition_relationships,
                    );
                }
                SupportedLanguage::CSharp => {
                    self.csharp_analyzer.add_definition_relationships(
                        &lang_state.definition_map,
                        &mut self.definition_relationships,
                    );
                }
                SupportedLanguage::TypeScript => {
                    self.typescript_analyzer.add_definition_relationships(
                        &lang_state.definition_map,
                        &lang_state.imported_symbol_map,
                        &mut self.definition_relationships,
                        &mut self.definition_imported_symbol_relationships,
                    );
                }
                SupportedLanguage::Rust => {
                    self.rust_analyzer.add_definition_relationships(
                        &lang_state.definition_map,
                        &lang_state.imported_symbol_map,
                        &mut self.definition_relationships,
                        &mut self.definition_imported_symbol_relationships,
                    );
                }
            }
        }

        GraphData {
            directory_nodes: self.directory_nodes,
            file_nodes: self.file_nodes,
            definition_nodes: self.definition_nodes,
            imported_symbol_nodes: self.imported_symbol_nodes,
            directory_relationships: self.directory_relationships,
            file_imported_symbol_relationships: self.file_imported_symbol_relationships,
            file_definition_relationships: self.file_definition_relationships,
            definition_relationships: self.definition_relationships,
            definition_imported_symbol_relationships: self
                .definition_imported_symbol_relationships,
        }
    }

    fn extract_file_system_entities_for(
        fs: &FileSystemAnalyzer,
        file_result: &FileProcessingResult,
        file_nodes: &mut Vec<FileNode>,
        directory_nodes: &mut Vec<DirectoryNode>,
        directory_relationships: &mut Vec<DirectoryRelationship>,
        created_directories: &mut std::collections::HashSet<String>,
        created_dir_relationships: &mut std::collections::HashSet<(String, String)>,
    ) {
        fs.create_directory_hierarchy(
            &file_result.file_path,
            directory_nodes,
            directory_relationships,
            created_directories,
            created_dir_relationships,
        );

        let file_node = fs.create_file_node(file_result);
        let relative_file_path = file_node.path.clone();
        if let Some(parent_dir) = fs.get_parent_directory(&file_result.file_path)
        {
            directory_relationships.push(DirectoryRelationship {
                from_path: parent_dir,
                to_path: relative_file_path.clone(),
                relationship_type: RelationshipType::DirContainsFile,
            });
        }
        file_nodes.push(file_node);
    }
}

/// Analysis statistics
#[derive(Debug, Clone)]
pub struct AnalysisStats {
    pub total_directories_created: usize,
    pub total_files_analyzed: usize,
    pub total_definitions_created: usize,
    pub total_imported_symbols_created: usize,
    pub total_directory_relationships: usize,
    pub total_file_definition_relationships: usize,
    pub total_file_imported_symbol_relationships: usize,
    pub total_definition_relationships: usize,
    pub total_definition_imported_symbol_relationships: usize,
    pub analysis_duration: Duration,
    pub files_by_language: HashMap<String, usize>,
    pub definitions_by_type: HashMap<String, usize>,
    pub imported_symbols_by_type: HashMap<String, usize>,
    pub relationships_by_type: HashMap<RelationshipType, usize>,
}

impl AnalysisStats {
    /// Create analysis statistics from graph data
    pub fn from_graph_data(graph_data: &GraphData, analysis_duration: Duration) -> Self {
        let mut files_by_language = HashMap::new();
        let mut definitions_by_type = HashMap::new();
        let mut imported_symbols_by_type = HashMap::new();
        let mut relationships_by_type = HashMap::new();

        // Count files by language
        for file_node in &graph_data.file_nodes {
            *files_by_language
                .entry(file_node.language.clone())
                .or_insert(0) += 1;
        }

        // Count definitions by type
        for definition_node in &graph_data.definition_nodes {
            *definitions_by_type
                .entry(definition_node.definition_type.as_str().to_string())
                .or_insert(0) += 1;
        }

        // Count imported symbols by type
        for imported_symbol_node in &graph_data.imported_symbol_nodes {
            *imported_symbols_by_type
                .entry(imported_symbol_node.import_type.as_str().to_string())
                .or_insert(0) += 1;
        }

        // Count relationships by type
        for rel in &graph_data.directory_relationships {
            *relationships_by_type
                .entry(rel.relationship_type)
                .or_insert(0) += 1;
        }
        for rel in &graph_data.file_definition_relationships {
            *relationships_by_type
                .entry(rel.relationship_type)
                .or_insert(0) += 1;
        }
        for rel in &graph_data.file_imported_symbol_relationships {
            *relationships_by_type
                .entry(rel.relationship_type)
                .or_insert(0) += 1;
        }
        for rel in &graph_data.definition_relationships {
            *relationships_by_type
                .entry(rel.relationship_type)
                .or_insert(0) += 1;
        }
        for rel in &graph_data.definition_imported_symbol_relationships {
            *relationships_by_type
                .entry(rel.relationship_type)
                .or_insert(0) += 1;
        }

        Self {
            total_directories_created: graph_data.directory_nodes.len(),
            total_files_analyzed: graph_data.file_nodes.len(),
            total_definitions_created: graph_data.definition_nodes.len(),
            total_imported_symbols_created: graph_data.imported_symbol_nodes.len(),
            total_directory_relationships: graph_data.directory_relationships.len(),
            total_file_definition_relationships: graph_data.file_definition_relationships.len(),
            total_file_imported_symbol_relationships: graph_data
                .file_imported_symbol_relationships
                .len(),
            total_definition_relationships: graph_data.definition_relationships.len(),
            total_definition_imported_symbol_relationships: graph_data
                .definition_imported_symbol_relationships
                .len(),
            analysis_duration,
            files_by_language,
            definitions_by_type,
            imported_symbols_by_type,
            relationships_by_type,
        }
    }

    /// Format statistics as a readable string
    pub fn format_stats(&self) -> String {
        let mut result = String::new();
        result.push_str(&format!(
            "📊 Analysis Statistics (completed in {:?}):\n",
            self.analysis_duration
        ));
        result.push_str(&format!(
            "  • Directories created: {}\n",
            self.total_directories_created
        ));
        result.push_str(&format!(
            "  • Files analyzed: {}\n",
            self.total_files_analyzed
        ));
        result.push_str(&format!(
            "  • Definitions created: {}\n",
            self.total_definitions_created
        ));
        result.push_str(&format!(
            "  • Imported symbols created: {}\n",
            self.total_imported_symbols_created
        ));
        result.push_str(&format!(
            "  • Directory relationships: {}\n",
            self.total_directory_relationships
        ));
        result.push_str(&format!(
            "  • File-definition relationships: {}\n",
            self.total_file_definition_relationships
        ));
        result.push_str(&format!(
            "  • File-imported-symbol relationships: {}\n",
            self.total_file_imported_symbol_relationships
        ));
        result.push_str(&format!(
            "  • Definition relationships: {}\n",
            self.total_definition_relationships
        ));

        if !self.files_by_language.is_empty() {
            result.push_str("  • Files by language:\n");
            for (language, count) in &self.files_by_language {
                result.push_str(&format!("    - {language}: {count}\n"));
            }
        }

        if !self.definitions_by_type.is_empty() {
            result.push_str("  • Definitions by type:\n");
            for (def_type, count) in &self.definitions_by_type {
                result.push_str(&format!("    - {def_type}: {count}\n"));
            }
        }

        if !self.imported_symbols_by_type.is_empty() {
            result.push_str("  • Imported symbols by type:\n");
            for (imported_symbol_type, count) in &self.imported_symbols_by_type {
                result.push_str(&format!("    - {imported_symbol_type}: {count}\n"));
            }
        }

        if !self.relationships_by_type.is_empty() {
            result.push_str("  • Relationships by type:\n");
            for (rel_type, count) in &self.relationships_by_type {
                let rel_type_str = rel_type.as_str();
                result.push_str(&format!("    - {rel_type_str}: {count}\n"));
            }
        }

        result
    }
}
