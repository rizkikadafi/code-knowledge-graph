use std::collections::HashSet;
use crate::indexer::{FileChanges, IndexingConfig, RepositoryIndexer};
use crate::project::source::PathFileSource;
use crate::stats::{ProjectStatistics, finalize_project_statistics};
use anyhow::Result;
use database::kuzu::database::KuzuDatabase;
use std::path::PathBuf;
use crate::analysis::types::GraphData;

pub struct DeployedIndexingExecutor {
    repository_path: PathBuf,
    database_path: PathBuf,
    parquet_path: PathBuf,
    config: IndexingConfig,
}

/// This is the executor for the deployed version of the indexer,
/// which is a statically linked binary to the GitLab Mesh (formerly GitLab Zoekt Indexer)
/// Golang binary that is used to index repositories alongside GitLab Rails.
/// See the design document for more details:
/// https://handbook.gitlab.com/handbook/engineering/architecture/design-documents/knowledge_graph/
///
/// The Golang Binary uses the `indexer-c-bindings` crate to interface with the Rust code.
/// See the Golang module (UPDATE ME) for the related code.
impl DeployedIndexingExecutor {
    pub fn new(
        repository_path: PathBuf,
        database_path: PathBuf,
        parquet_path: PathBuf,
        config: IndexingConfig,
    ) -> Self {
        Self {
            repository_path,
            database_path,
            parquet_path,
            config,
        }
    }

    pub async fn execute(&self) -> Result<ProjectStatistics, String> {
        let repo_name = std::path::Path::new(&self.repository_path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("unknown")
            .to_string();

        let indexer = RepositoryIndexer::new(
            repo_name.clone(),
            self.repository_path
                .to_str()
                .expect("Expected string")
                .to_string(),
        );
        let file_source = PathFileSource::from_path(self.repository_path.clone());
        let database = KuzuDatabase::new();

        let result = indexer
            .process_files_full_with_database(
                &database,
                file_source,
                &self.config,
                self.parquet_path.to_str().unwrap(),
                self.database_path.to_str().unwrap(),
            )
            .await
            .map_err(|e| e.to_string());

        match result {
            Ok(result) => Ok(finalize_project_statistics(
                repo_name,
                self.repository_path.to_str().unwrap().to_string(),
                result.total_processing_time,
                result.graph_data.as_ref().unwrap(),
                result.writer_result.as_ref().unwrap(),
            )),
            Err(e) => Err(e.to_string()),
        }
    }

    pub async fn execute_reindexing(&self,
                                   changed_files: Vec<String>, deleted_files: Vec<String>) -> Result<ProjectStatistics, String> {
        let repo_name = std::path::Path::new(&self.repository_path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("unknown")
            .to_string();

        let mut indexer = RepositoryIndexer::new(
            repo_name.clone(),
            self.repository_path
                .to_str()
                .expect("Expected string")
                .to_string(),
        );
        // let file_source = PathFileSource::from_path(self.repository_path.clone());
        let database = KuzuDatabase::new();

        println!("*****************************");
        println!("{:?}", changed_files);
        println!("*****************************");

        // TODO: You need to include the deleted_files. Figure out how they work
        // You might need to create a new struct method
        let file_changes = FileChanges{
            changed_files: changed_files.into_iter().collect(),
            deleted_files: HashSet::new(),
            changed_dirs: HashSet::new(),
            deleted_dirs: HashSet::new()
        };

        println!("{:?}", file_changes);

        println!("{}", self.repository_path.to_str().unwrap());
        println!("{}", self.database_path.to_str().unwrap());
        println!("{}", self.parquet_path.to_str().unwrap());

        let result = indexer
            .reindex_repository(
                &database,
                file_changes,
                &self.config,
                self.database_path.to_str().unwrap(),
                self.parquet_path.to_str().unwrap()
            )
            .await
            .map_err(|e| e.to_string());

        match result {
            Ok(ref result) => {
                println!("****************** 0")
            }, Err(ref e) => {
                println!("****************** 1")
            },
        }

        // The upstream doesn't return graph_data, so we are setting an empty one.
        // See how the other callers are handling it
        let graph_data = &GraphData {
            directory_nodes: vec![],
            file_nodes: vec![],
            definition_nodes: vec![],
            imported_symbol_nodes: vec![],
            directory_relationships: vec![],
            file_imported_symbol_relationships: vec![],
            file_definition_relationships: vec![],
            definition_relationships: vec![],
            definition_imported_symbol_relationships: vec![],
        };

        match result {
            Ok(result) => Ok(finalize_project_statistics(
                repo_name,
                self.repository_path.to_str().unwrap().to_string(),
                result.total_processing_time,
                graph_data,
                result.writer_result.as_ref().unwrap(),
            )),
            Err(e) => Err(e.to_string()),
        }
    }
}
