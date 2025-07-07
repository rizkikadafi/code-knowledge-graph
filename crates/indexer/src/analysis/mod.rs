pub mod extractors;
pub mod files;
pub mod ruby;
pub mod typescript;

use crate::parsing::processor::FileProcessingResult;
use parser_core::ruby::types::RubyDefinitionType;
use crate::analysis::typescript::TypeScriptDefinitionType;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};
use crate::analysis::extractors::runner::ExtractorRunner;
use crate::database::utils::NodeIdGenerator;

// Re-export the sub-module functionality
pub use files::FileSystemAnalyzer;
pub use ruby::RubyAnalyzer;
pub use typescript::TypeScriptAnalyzer;

/// Wrapper for TypeScriptDefinitionType to handle serialization
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum TypeScriptDefinitionTypeWrapper {
    Function,
    Class,
    Interface,
    Type,
    Enum,
    Namespace,
    Method,
    NamedArrowFunction,
    NamedFunctionExpression,
    NamedGeneratorFunctionExpression,
    NamedClassExpression,
    NamedCallExpression,
}

impl From<TypeScriptDefinitionType> for TypeScriptDefinitionTypeWrapper {
    fn from(ts_type: TypeScriptDefinitionType) -> Self {
        match ts_type {
            TypeScriptDefinitionType::Function => Self::Function,
            TypeScriptDefinitionType::Class => Self::Class,
            TypeScriptDefinitionType::Interface => Self::Interface,
            TypeScriptDefinitionType::Type => Self::Type,
            TypeScriptDefinitionType::Enum => Self::Enum,
            TypeScriptDefinitionType::Namespace => Self::Namespace,
            TypeScriptDefinitionType::Method => Self::Method,
            TypeScriptDefinitionType::NamedArrowFunction => Self::NamedArrowFunction,
            TypeScriptDefinitionType::NamedFunctionExpression => Self::NamedFunctionExpression,
            TypeScriptDefinitionType::NamedGeneratorFunctionExpression => Self::NamedGeneratorFunctionExpression,
            TypeScriptDefinitionType::NamedClassExpression => Self::NamedClassExpression,
            TypeScriptDefinitionType::NamedCallExpression => Self::NamedCallExpression,
        }
    }
}

/// Structured graph data ready for writing to Parquet files
#[derive(Debug, Clone)]
pub struct GraphData {
    /// Directory nodes to be written to directories.parquet
    pub directory_nodes: Vec<DirectoryNode>,
    /// File nodes to be written to files.parquet
    pub file_nodes: Vec<FileNode>,
    /// Definition nodes to be written to definitions.parquet  
    pub definition_nodes: Vec<DefinitionNode>,
    /// Directory relationships to be written to directory_relationships.parquet
    pub directory_relationships: Vec<DirectoryRelationship>,
    /// File-to-definition relationships to be written to file_definition_relationships.parquet
    pub file_definition_relationships: Vec<FileDefinitionRelationship>,
    /// Definition-to-definition relationships to be written to definition_relationships.parquet
    pub definition_relationships: Vec<DefinitionRelationship>,
    /// Custom nodes from extractors, grouped by label
    pub custom_nodes: HashMap<String, Vec<serde_json::Value>>,
    /// Custom relationships from extractors, grouped by label
    pub custom_relationships: HashMap<String, Vec<serde_json::Value>>,
}

/// Represents a directory node in the graph
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DirectoryNode {
    /// Relative path from repository root
    pub path: String,
    /// Absolute path on filesystem
    pub absolute_path: String,
    /// Repository name
    pub repository_name: String,
    /// Directory name (last component of path)
    pub name: String,
}

/// Represents a file node in the graph
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileNode {
    /// Relative path from repository root
    pub path: String,
    /// Absolute path on filesystem
    pub absolute_path: String,
    /// Programming language detected
    pub language: String,
    /// Repository name
    pub repository_name: String,
    /// File extension
    pub extension: String,
    /// File name (last component of path)
    pub name: String,
}

/// Represents a single location where a definition is found
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DefinitionLocation {
    /// File path where this definition location is found
    pub file_path: String,
    /// Start byte position in the file
    pub start_byte: i64,
    /// End byte position in the file  
    pub end_byte: i64,
    /// Line number where definition starts
    pub line_number: i32,
}

/// Unified definition type that supports both Ruby and TypeScript
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum UnifiedDefinitionType {
    Ruby(RubyDefinitionType),
    TypeScript(TypeScriptDefinitionTypeWrapper),
}

impl std::fmt::Display for UnifiedDefinitionType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UnifiedDefinitionType::Ruby(ruby_type) => write!(f, "{:?}", ruby_type),
            UnifiedDefinitionType::TypeScript(ts_type) => write!(f, "{:?}", ts_type),
        }
    }
}

impl UnifiedDefinitionType {
    pub fn as_str(&self) -> String {
        match self {
            UnifiedDefinitionType::Ruby(ruby_type) => format!("{:?}", ruby_type),
            UnifiedDefinitionType::TypeScript(ts_type) => format!("{:?}", ts_type),
        }
    }
}

/// Represents a definition node in the graph (can span multiple files for Ruby modules/classes)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DefinitionNode {
    /// Fully qualified name (unique identifier)
    pub fqn: String,
    /// Definition name
    pub name: String,
    /// Type of definition (Class, Module, Method, etc.)
    pub definition_type: UnifiedDefinitionType,
    /// All file locations where this definition is found (for Ruby module reopening)
    pub file_locations: Vec<DefinitionLocation>,
}

impl DefinitionNode {
    /// Create a new DefinitionNode with a single location (Ruby)
    pub fn new(
        fqn: String,
        name: String,
        definition_type: RubyDefinitionType,
        location: DefinitionLocation,
    ) -> Self {
        Self {
            fqn,
            name,
            definition_type: UnifiedDefinitionType::Ruby(definition_type),
            file_locations: vec![location],
        }
    }

    /// Create a new DefinitionNode with a single location (TypeScript)
    pub fn new_typescript(
        fqn: String,
        name: String,
        definition_type: TypeScriptDefinitionType,
        location: DefinitionLocation,
    ) -> Self {
        Self {
            fqn,
            name,
            definition_type: UnifiedDefinitionType::TypeScript(TypeScriptDefinitionTypeWrapper::from(definition_type)),
            file_locations: vec![location],
        }
    }

    /// Add a new file location to this definition (for Ruby module reopening)
    pub fn add_location(&mut self, location: DefinitionLocation) {
        self.file_locations.push(location);
    }

    /// Get the primary (first) file location for this definition
    pub fn primary_location(&self) -> Option<&DefinitionLocation> {
        self.file_locations.first()
    }
}

/// Represents a relationship between directories and files
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DirectoryRelationship {
    /// Source path (directory path)
    pub from_path: String,
    /// Target path (directory or file path)
    pub to_path: String,
    /// Type of relationship ("DIR_CONTAINS_DIR" or "DIR_CONTAINS_FILE")
    pub relationship_type: String,
}

/// Represents a relationship between a file and a definition
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileDefinitionRelationship {
    /// File path (foreign key to FileNode.path)
    pub file_path: String,
    /// Definition FQN (foreign key to DefinitionNode.fqn)
    pub definition_fqn: String,
    /// Type of relationship (always "DEFINES" for now)
    pub relationship_type: String,
}

/// Represents a hierarchical relationship between definitions
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DefinitionRelationship {
    // /// Parent definition file path (foreign key to FileNode.path)
    // pub from_file_path: String,
    // /// Child definition file path (foreign key to FileNode.path)
    // pub to_file_path: String,
    /// Parent definition FQN (foreign key to DefinitionNode.fqn)
    pub from_definition_fqn: String,
    /// Child definition FQN (foreign key to DefinitionNode.fqn)
    pub to_definition_fqn: String,
    /// Type of relationship (e.g., "MODULE_TO_CLASS", "CLASS_TO_METHOD", etc.)
    pub relationship_type: String,
}

/// Analysis service that orchestrates the transformation of parsing results into graph data
pub struct AnalysisService {
    repository_name: String,
    repository_path: String,
    filesystem_analyzer: FileSystemAnalyzer,
    ruby_analyzer: RubyAnalyzer,
    typescript_analyzer: TypeScriptAnalyzer,
    extractor_runner: ExtractorRunner,
}

impl AnalysisService {
    /// Create a new analysis service
    pub fn new(repository_name: String, repository_path: String) -> Self {
        let filesystem_analyzer =
            FileSystemAnalyzer::new(repository_name.clone(), repository_path.clone());
        let ruby_analyzer = RubyAnalyzer::new();
        let typescript_analyzer = TypeScriptAnalyzer::new();
        let mut extractor_runner = ExtractorRunner::new();
        if let Err(e) = extractor_runner.load_extractors(&std::path::Path::new(&repository_path)) {
            log::warn!("Could not load extractors: {}", e);
        }

        Self {
            repository_name,
            repository_path,
            filesystem_analyzer,
            ruby_analyzer,
            typescript_analyzer,
            extractor_runner,
        }
    }

    /// Analyze file processing results and transform them into graph data
    pub fn analyze_results(
        &self,
        file_results: &Vec<FileProcessingResult>,
    ) -> Result<GraphData, String> {
        let start_time = Instant::now();
        log::info!(
            "Starting analysis of {} file results for repository '{}' at '{}'",
            file_results.len(),
            self.repository_name,
            self.repository_path
        );

        let mut directory_nodes = Vec::new();
        let mut file_nodes = Vec::new();
        let mut directory_relationships = Vec::new();
        let mut file_definition_relationships = Vec::new();
        let mut definition_relationships = Vec::new();

        // Track created directories and merged definitions
        let mut created_directories = HashSet::new();
        let mut created_dir_relationships = HashSet::new();
        let mut merged_definitions = HashMap::new();
        let mut merged_typescript_definitions = HashMap::new();

        for file_result in file_results {
            // Create directory nodes and relationships for this file's path
            self.filesystem_analyzer.create_directory_hierarchy(
                &file_result.file_path,
                &mut directory_nodes,
                &mut directory_relationships,
                &mut created_directories,
                &mut created_dir_relationships,
            )?;

            // Create file node
            let file_node = self.filesystem_analyzer.create_file_node(file_result)?;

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
                    relationship_type: "DIR_CONTAINS_FILE".to_string(),
                });
            }

            file_nodes.push(file_node);

            // Process definitions from this file
            if file_result.is_supported {
                // Process Ruby definitions
                self.ruby_analyzer.process_definitions(
                    file_result,
                    &relative_file_path,
                    &mut merged_definitions,
                    &mut file_definition_relationships,
                )?;
            }

            // Process TypeScript definitions (works for any file type)
            self.typescript_analyzer.process_definitions(
                file_result,
                &relative_file_path,
                &mut merged_typescript_definitions,
                &mut file_definition_relationships,
            )?;
        }

        // Extract final definition nodes and create relationships
        let mut definition_nodes = self.ruby_analyzer.finalize_definitions_and_relationships(
            merged_definitions,
            &mut definition_relationships,
        );

        // Add TypeScript definitions
        let typescript_definitions = self.typescript_analyzer.finalize_definitions_and_relationships(
            merged_typescript_definitions,
            &mut definition_relationships,
        );
        definition_nodes.extend(typescript_definitions);

        let mut graph_data = GraphData {
            directory_nodes,
            file_nodes,
            definition_nodes,
            directory_relationships,
            file_definition_relationships,
            definition_relationships,
            custom_nodes: HashMap::new(),
            custom_relationships: HashMap::new(),
        };

        // Create NodeIdGenerator and assign IDs to all nodes before running extractors
        let mut node_id_generator = NodeIdGenerator::new();
        
        // Assign IDs to all nodes so extractors can reference them
        for dir_node in &graph_data.directory_nodes {
            node_id_generator.get_or_assign_directory_id(&dir_node.path);
        }
        for file_node in &graph_data.file_nodes {
            node_id_generator.get_or_assign_file_id(&file_node.path);
        }
        for def_node in &graph_data.definition_nodes {
            node_id_generator.get_or_assign_definition_id(&def_node.fqn);
        }

        // Run custom extractors with access to node IDs
        self.extractor_runner.run(&mut graph_data, &mut node_id_generator);

        let analysis_time = start_time.elapsed();
        log::info!(
            "Analysis completed in {:?}: {} directories, {} files, {} definitions ({} total locations), {} total relationships",
            analysis_time,
            graph_data.directory_nodes.len(),
            graph_data.file_nodes.len(),
            graph_data.definition_nodes.len(),
            graph_data.definition_nodes
                .iter()
                .map(|d| d.file_locations.len())
                .sum::<usize>(),
            graph_data.directory_relationships.len()
                + graph_data.file_definition_relationships.len()
                + graph_data.definition_relationships.len()
                + graph_data.custom_relationships.values().map(|v| v.len()).sum::<usize>()
        );

        Ok(graph_data)
    }
}

/// Analysis statistics
#[derive(Debug, Clone)]
pub struct AnalysisStats {
    pub total_directories_created: usize,
    pub total_files_analyzed: usize,
    pub total_definitions_created: usize,
    pub total_directory_relationships: usize,
    pub total_file_definition_relationships: usize,
    pub total_definition_relationships: usize,
    pub analysis_duration: Duration,
    pub files_by_language: HashMap<String, usize>,
    pub definitions_by_type: HashMap<String, usize>,
    pub relationships_by_type: HashMap<String, usize>,
}

impl AnalysisStats {
    /// Create analysis statistics from graph data
    pub fn from_graph_data(graph_data: &GraphData, analysis_duration: Duration) -> Self {
        let mut files_by_language = HashMap::new();
        let mut definitions_by_type = HashMap::new();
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
                .entry(definition_node.definition_type.to_string())
                .or_insert(0) += 1;
        }

        // Count relationships by type
        for rel in &graph_data.directory_relationships {
            *relationships_by_type
                .entry(rel.relationship_type.clone())
                .or_insert(0) += 1;
        }
        for rel in &graph_data.file_definition_relationships {
            *relationships_by_type
                .entry(rel.relationship_type.clone())
                .or_insert(0) += 1;
        }
        for rel in &graph_data.definition_relationships {
            *relationships_by_type
                .entry(rel.relationship_type.clone())
                .or_insert(0) += 1;
        }

        // Also count custom relationships
        for (label, rels) in &graph_data.custom_relationships {
            *relationships_by_type.entry(label.clone()).or_insert(0) += rels.len();
        }

        Self {
            total_directories_created: graph_data.directory_nodes.len(),
            total_files_analyzed: graph_data.file_nodes.len(),
            total_definitions_created: graph_data.definition_nodes.len(),
            total_directory_relationships: graph_data.directory_relationships.len(),
            total_file_definition_relationships: graph_data.file_definition_relationships.len(),
            total_definition_relationships: graph_data.definition_relationships.len(),
            analysis_duration,
            files_by_language,
            definitions_by_type,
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
            "  • Directory relationships: {}\n",
            self.total_directory_relationships
        ));
        result.push_str(&format!(
            "  • File-definition relationships: {}\n",
            self.total_file_definition_relationships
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

        if !self.relationships_by_type.is_empty() {
            result.push_str("  • Relationships by type:\n");
            for (rel_type, count) in &self.relationships_by_type {
                result.push_str(&format!("    - {rel_type}: {count}\n"));
            }
        }

        result
    }
}
