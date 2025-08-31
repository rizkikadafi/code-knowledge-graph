use crate::analysis::AnalysisService;
use crate::indexer::{IndexingConfig, RepositoryIndexer};
use crate::project::source::{FileSource, PathFileSource};
use crate::temporal::types::{CommitAnalysisResult, DefinitionIdentity, DefinitionRelationshipIdentity, FileDefinitionRelationshipIdentity, FileIdentity, TemporalCommit};
use crate::temporal::TemporalConfig;
use std::collections::HashSet;
use std::process::Command;
use tempfile::TempDir;
use tracing::{debug, info};

/// Creates graph snapshots for specific commits
pub struct SnapshotCreator {
    config: TemporalConfig,
}

impl SnapshotCreator {
    pub fn new(config: TemporalConfig) -> Self {
        Self { config }
    }

    /// Create a snapshot of the repository at a specific commit
    pub async fn create_snapshot(
        &self,
        commit: &TemporalCommit,
    ) -> Result<CommitAnalysisResult, String> {
        info!(
            "Creating snapshot for commit {} ({})",
            commit.sha, commit.message
        );

        // Create temporary directory for this commit's checkout
        let temp_dir = TempDir::new()
            .map_err(|e| format!("Failed to create temp directory: {}", e))?;
        let checkout_path = temp_dir.path();

        // Checkout the commit to temporary location
        self.checkout_commit(&commit.sha, checkout_path)?;

        // Run analysis on the checked-out code
        let graph_data = self.analyze_commit(checkout_path).await?;

        // Extract present entities from the analysis result
        let present_definitions = self.extract_definition_identities(&graph_data.definition_nodes);
        let present_files = self.extract_file_identities(&graph_data.file_nodes);
        let present_file_definition_relationships =
            self.extract_file_definition_relationship_identities(&graph_data.file_definition_relationships);
        let present_definition_relationships =
            self.extract_definition_relationship_identities(&graph_data.definition_relationships);

        // Clean up temp directory
        drop(temp_dir);

        Ok(CommitAnalysisResult {
            commit: commit.clone(),
            graph_data,
            present_definitions,
            present_files,
            present_file_definition_relationships,
            present_definition_relationships,
        })
    }

    /// Checkout a specific commit to a temporary directory
    fn checkout_commit(&self, sha: &str, checkout_path: &std::path::Path) -> Result<(), String> {
        debug!("Checking out commit {} to {:?}", sha, checkout_path);

        let git_command = format!("git -C {} archive --format=tar {} | tar -xf - -C {}",
            &self.config.repository_path,
            sha,
            checkout_path.to_string_lossy());

        let output = Command::new("sh")
            .arg("-c")
            .arg(&git_command)
            .output()
            .map_err(|e| format!("Failed to execute git archive: {}", e))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("Git archive failed: {}", stderr));
        }

        Ok(())
    }

    /// Create file source for the checked-out repository
    fn create_file_source(&self, checkout_path: &std::path::Path) -> Result<PathFileSource, String> {
        debug!("Creating file source for checkout path: {:?}", checkout_path);
        
        // Use PathFileSource to discover files in the checked-out directory
        let file_source = PathFileSource::from_path(checkout_path.to_path_buf());
        
        Ok(file_source)
    }

    /// Run full analysis on the checked-out commit
    async fn analyze_commit(&self, checkout_path: &std::path::Path) -> Result<crate::analysis::types::GraphData, String> {
        debug!("Running analysis pipeline on checkout path: {:?}", checkout_path);
        
        // Create file source for the checked-out directory
        let file_source = self.create_file_source(checkout_path)?;
        
        // Create a temporary indexer for this checkout
        let indexer = RepositoryIndexer::new(
            self.config.repository_name.clone(),
            checkout_path.to_string_lossy().to_string(),
        );
        
        // Use minimal indexing config for temporal snapshots
        let config = IndexingConfig {
            worker_threads: 1, // Single thread for simplicity
            max_file_size: 5_000_000,
            respect_gitignore: false, // Process all files in checkout
        };
        
        // Get files from the source
        let files = file_source.get_files(&config)
            .map_err(|e| format!("Failed to get files: {}", e))?;
        
        if files.is_empty() {
            debug!("No files found in checkout, returning empty GraphData");
            return Ok(crate::analysis::types::GraphData::default());
        }
        
        // Parse files asynchronously (we're already in an async context)
        let (file_results, _skipped, _errored, _errors) = indexer.parse_files(files, &config).await
            .map_err(|e| format!("Failed to parse files: {}", e))?;
        
        // Run analysis service on the results
        let mut analysis_service = AnalysisService::new(
            self.config.repository_name.clone(),
            checkout_path.to_string_lossy().to_string(),
        );
        
        let graph_data = analysis_service.analyze_results(&file_results)
            .map_err(|e| format!("Failed to analyze results: {}", e))?;
        
        debug!("Analysis completed: {} definitions, {} files, {} relationships",
               graph_data.definition_nodes.len(),
               graph_data.file_nodes.len(),
               graph_data.definition_relationships.len());
        
        Ok(graph_data)
    }

    /// Extract definition identities from graph data
    fn extract_definition_identities(&self, definitions: &[crate::analysis::types::DefinitionNode]) -> HashSet<DefinitionIdentity> {
        definitions
            .iter()
            .map(|def| DefinitionIdentity {
                repository_name: self.config.repository_name.clone(),
                fqn: def.fqn.clone(),
                definition_type: def.definition_type.as_str().to_string(),
            })
            .collect()
    }

    /// Extract file identities from graph data
    fn extract_file_identities(&self, files: &[crate::analysis::types::FileNode]) -> HashSet<FileIdentity> {
        files
            .iter()
            .map(|file| FileIdentity {
                repository_name: self.config.repository_name.clone(),
                path: file.path.clone(),
                language: file.language.clone(),
            })
            .collect()
    }

    /// Extract file-definition relationship identities
    fn extract_file_definition_relationship_identities(
        &self,
        relationships: &[crate::analysis::types::FileDefinitionRelationship],
    ) -> HashSet<FileDefinitionRelationshipIdentity> {
        relationships
            .iter()
            .map(|rel| FileDefinitionRelationshipIdentity {
                repository_name: self.config.repository_name.clone(),
                file_path: rel.file_path.clone(),
                definition_fqn: rel.definition_fqn.clone(),
                relationship_type: rel.relationship_type.as_str().to_string(),
            })
            .collect()
    }

    /// Extract definition-definition relationship identities
    fn extract_definition_relationship_identities(
        &self,
        relationships: &[crate::analysis::types::DefinitionRelationship],
    ) -> HashSet<DefinitionRelationshipIdentity> {
        relationships
            .iter()
            .map(|rel| DefinitionRelationshipIdentity {
                repository_name: self.config.repository_name.clone(),
                from_fqn: rel.from_definition_fqn.clone(),
                to_fqn: rel.to_definition_fqn.clone(),
                relationship_type: rel.relationship_type.as_str().to_string(),
            })
            .collect()
    }
}
