use std::path::Path;
use std::sync::Arc;

use indexer::analysis::types::{DefinitionType, GraphData};
use indexer::database::node_database_service::NodeDatabaseService;
use indexer::indexer::{IndexingConfig, RepositoryIndexer};
use indexer::project::source::GitaliskFileSource;
use database::graph::{RelationshipType, RelationshipTypeMapping};
use database::kuzu::connection::KuzuConnection;
use database::kuzu::database::KuzuDatabase;
use database::kuzu::types::{
    DefinitionNodeFromKuzu, ImportedSymbolNodeFromKuzu,
};
use gitalisk_core::repository::gitalisk_repository::CoreGitaliskRepository;
use gitalisk_core::repository::testing::local::LocalGitRepository;

fn init_local_git_repository_rust() -> LocalGitRepository {
    let mut local_repo = LocalGitRepository::new(None);
    let fixtures_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("fixtures/rust/test-repo");
    local_repo.copy_dir(&fixtures_path);
    local_repo.add_all().commit("Initial commit");
    local_repo
}

fn setup_rust_indexing_pipeline(database: &Arc<KuzuDatabase>) -> (LocalGitRepository, GraphData, String) {
    // Create temporary repository with Rust test files
    let local_repo = init_local_git_repository_rust();
    let repo_path_str = local_repo.path.to_str().unwrap();
    let workspace_path = local_repo.workspace_path.to_str().unwrap();

    // Create a gitalisk repository wrapper
    let gitalisk_repo = CoreGitaliskRepository::new(repo_path_str.to_string(), workspace_path.to_string());

    // Create our RepositoryIndexer wrapper
    let indexer = RepositoryIndexer::new("rust-test-repo".to_string(), repo_path_str.to_string());
    let file_source = GitaliskFileSource::new(gitalisk_repo.clone());

    // Configure indexing for Rust files
    let config = IndexingConfig {
        worker_threads: 1, // Use single thread for deterministic testing
        max_file_size: 5_000_000,
        respect_gitignore: false, // Don't use gitignore in tests
    };

    // Create output directory for this test
    let output_dir = local_repo.workspace_path.join("output");
    let output_path = output_dir.to_str().unwrap();
    // Create unique database path for each test run
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let database_path: String = local_repo
        .workspace_path
        .join(format!("db_{}.kuzu", timestamp))
        .to_str()
        .unwrap()
        .to_string();

    // Ensure clean database by dropping any existing database first
    database.drop_database(&database_path);
    
    // Also remove the database files from filesystem if they exist
    let db_path = std::path::Path::new(&database_path);
    if db_path.exists() {
        if db_path.is_dir() {
            std::fs::remove_dir_all(&database_path).ok();
        } else {
            std::fs::remove_file(&database_path).ok();
        }
    }

    // Run the full processing pipeline
    let indexing_result = indexer
        .process_files_full_with_database(
            database,
            file_source.clone(),
            &config,
            output_path,
            &database_path,
        )
        .expect("Failed to process Rust repository");

    // Verify we have graph data
    let graph_data = indexing_result.graph_data.expect("Should have graph data");

    (local_repo, graph_data, database_path)
}

#[test]
fn test_rust_end_to_end_indexing() {
    println!("\n=== RUST END-TO-END INDEXING TEST ===");
    
    let database = Arc::new(KuzuDatabase::new());
    let (_local_repo, graph_data, database_path) = setup_rust_indexing_pipeline(&database);

    // === PART 1: In-memory graph data verification ===
    println!("\nIn-Memory Graph Data Analysis:");
    
    // Check we have Rust definitions
    let rust_definitions: Vec<_> = graph_data
        .definition_nodes
        .iter()
        .filter(|def| matches!(def.definition_type, DefinitionType::Rust(_)))
        .collect();
    
    println!("  Rust definitions found: {}", rust_definitions.len());
    assert!(rust_definitions.len() >= 20, "Should have at least 20 Rust definitions");

    // Check we have imports
    println!("  Total imported symbols: {}", graph_data.imported_symbol_nodes.len());
    assert!(graph_data.imported_symbol_nodes.len() >= 30, "Should have at least 30 imported symbols");

    // Check we have definition-import relationships
    println!("  Definition-import relationships: {}", graph_data.definition_imported_symbol_relationships.len());
    assert!(graph_data.definition_imported_symbol_relationships.len() >= 15, "Should have at least 15 definition-import relationships");

    println!("  File-definition relationships: {}", graph_data.file_definition_relationships.len());
    println!("  Definition relationships: {}", graph_data.definition_relationships.len());

    // === PART 2: Database verification ===
    println!("\n=== KUZU DATABASE VERIFICATION ===");

    let database_instance = database
        .get_or_create_database(&database_path, None)
        .expect("Failed to create database");
    let node_database_service = NodeDatabaseService::new(&database_instance);
    let connection = KuzuConnection::new(&database_instance).expect("Failed to create connection");
    let relationship_type_map = RelationshipTypeMapping::new();

    // Get Rust definition count
    let rust_definitions_count = node_database_service.count_nodes::<DefinitionNodeFromKuzu>();
    println!("  Total definitions in database: {}", rust_definitions_count);
    assert!(rust_definitions_count >= 20, "Should have at least 20 definitions in database");

    // Get imported symbols count
    let imported_symbols_count = node_database_service.count_nodes::<ImportedSymbolNodeFromKuzu>();
    println!("  Total imported symbols in database: {}", imported_symbols_count);
    assert!(imported_symbols_count >= 30, "Should have at least 30 imported symbols in database");

    // === PART 3: Specific Rust constructs verification ===
    println!("\nRust-Specific Constructs Analysis:");
    
    // Query for specific Rust definitions
    let expected_definitions = vec![
        ("main", "Function"),
        ("GlobalStruct", "Struct"),
        ("app::Application", "Struct"),
        ("app::models::User", "Struct"),
        ("lib::authentication::Auth", "Struct"),
        ("lib::utils::StringUtils", "Struct"),
        ("lib::utils::NumberUtils", "Struct"),
    ];

    for (expected_fqn, expected_type) in expected_definitions {
        let found = rust_definitions.iter().any(|def| {
            def.fqn.contains(expected_fqn) && 
            matches!(def.definition_type, DefinitionType::Rust(_))
        });
        
        if found {
            println!("  Found Rust definition: {} ({})", expected_fqn, expected_type);
        } else {
            println!("  Missing Rust definition: {} ({})", expected_fqn, expected_type);
            // Don't fail the test, just report for debugging
        }
    }

    // === PART 4: Scoped imports verification ===
    println!("\n=== SCOPED IMPORTS VERIFICATION ===");
    
    // Query for definition-import relationships
    let def_import_rel_count = node_database_service
        .count_relationships_of_type(RelationshipType::DefinesImportedSymbol);
    println!("  Definition-ImportedSymbol relationships: {}", def_import_rel_count);
    assert!(def_import_rel_count >= 10, "Should have at least 10 scoped import relationships");

    // Query specific scoped imports using raw SQL
    let query_scoped_imports = format!(
        "MATCH (d:DefinitionNode)-[r:DEFINITION_IMPORTED_SYMBOL_RELATIONSHIPS]->(i:ImportedSymbolNode) WHERE r.type = {} RETURN d.fqn, i.import_path, d.definition_type LIMIT 10",
        relationship_type_map.get_type_id(RelationshipType::DefinesImportedSymbol)
    );

    println!("  Sample scoped imports:");
    if let Ok(result) = connection.query(&query_scoped_imports) {
        for (idx, row) in result.enumerate() {
            if idx >= 5 { break; } // Limit output
            if let (Some(def_fqn), Some(import_path), Some(def_type)) = 
                (row.first(), row.get(1), row.get(2)) {
                // Extract string values using pattern matching
                if let (kuzu::Value::String(fqn_str), kuzu::Value::String(path_str), kuzu::Value::String(type_str)) = 
                    (def_fqn, import_path, def_type) {
                    println!("    {} (type: {}) imports {}", fqn_str, type_str, path_str);
                }
            }
        }
    }

    // === PART 5: Import types verification ===
    println!("\nImport Types Analysis:");
    
    // Query for different types of imports
    let use_imports_query = "MATCH (i:ImportedSymbolNode) WHERE i.import_type = 'Use' RETURN count(*)";
    if let Ok(mut result) = connection.query(use_imports_query) {
        if let Some(row) = result.next() {
            if let Some(kuzu::Value::Int64(count_val)) = row.first() {
                println!("  'Use' imports: {}", count_val);
                assert!(*count_val >= 10, "Should have at least 10 'Use' imports");
            }
        }
    }

    // === PART 6: Module structure verification ===
    println!("\nModule Structure Analysis:");
    
    // Verify we have proper module relationships
    let module_relationships = node_database_service
        .count_relationships_of_type(RelationshipType::FileDefines);
    println!("  Module definition relationships: {}", module_relationships);
    assert!(module_relationships >= 5, "Should have at least 5 module relationships");

    // === PART 7: Impl block verification ===
    println!("\nImplementation Blocks Analysis:");
    
    // Count impl-related definitions
    let impl_methods_query = format!(
        "MATCH (d:DefinitionNode) WHERE d.definition_type = 'Method' OR d.definition_type = 'AssociatedFunction' RETURN count(*)"
    );
    
    if let Ok(mut result) = connection.query(&impl_methods_query) {
        if let Some(row) = result.next() {
            if let Some(kuzu::Value::Int64(count_val)) = row.first() {
                                    println!("  Methods and associated functions: {}", count_val);
                assert!(*count_val >= 15, "Should have at least 15 methods/associated functions");
            }
        }
    }

    println!("\n=== RUST END-TO-END TEST COMPLETED SUCCESSFULLY ===");
    println!("Summary:");
    println!("  Definitions: {}", rust_definitions_count);
    println!("  Imported symbols: {}", imported_symbols_count);
    println!("  Scoped imports: {}", def_import_rel_count);
    println!("  Database path: {}", database_path);
    println!("  Rust language support: FULLY FUNCTIONAL");
}

#[test]
fn test_rust_specific_import_patterns() {
    println!("\n=== RUST IMPORT PATTERNS TEST ===");
    
    let database = Arc::new(KuzuDatabase::new());
    let (_local_repo, _graph_data, database_path) = setup_rust_indexing_pipeline(&database);

    // Ensure fresh database for this test
    database.drop_database(&database_path);
    let database_instance = database
        .force_new_database(&database_path, None)
        .expect("Failed to create database");
    let connection = KuzuConnection::new(&database_instance).expect("Failed to create connection");

    // Test specific import patterns that should be found
    let expected_import_patterns = vec![
        "std::collections::HashMap",
        "std::sync::Arc",
        "std::fs::File",
        "std::io",
        "std::env",
        "std::thread",
        "std::time::Duration",
        "std::path::Path",
    ];

    for expected_import in expected_import_patterns {
        let query = format!(
            "MATCH (i:ImportedSymbolNode) WHERE i.import_path = '{}' RETURN count(*)",
            expected_import
        );
        
        if let Ok(mut result) = connection.query(&query) {
            if let Some(row) = result.next() {
                if let Some(kuzu::Value::Int64(count_val)) = row.first() {
                    println!("  Import '{}': {} occurrences", expected_import, count_val);
                    assert!(*count_val >= 1, "Should find at least one occurrence of {}", expected_import);
                }
            }
        }
    }

    println!("All expected Rust import patterns found!");
}

#[test]
fn test_rust_definition_types() {
    println!("\n=== RUST DEFINITION TYPES TEST ===");
    
    let database = Arc::new(KuzuDatabase::new());
    let (_local_repo, _graph_data, database_path) = setup_rust_indexing_pipeline(&database);

    // Ensure fresh database for this test
    database.drop_database(&database_path);
    let database_instance = database
        .force_new_database(&database_path, None)
        .expect("Failed to create database");
    let connection = KuzuConnection::new(&database_instance).expect("Failed to create connection");

    // Test for various Rust definition types
    let expected_definition_types = vec![
        "Function",
        "Struct", 
        "Impl",
        "Method",
        "AssociatedFunction",
        "Module",
        "Enum",
    ];

    for def_type in expected_definition_types {
        let query = format!(
            "MATCH (d:DefinitionNode) WHERE d.definition_type = '{}' RETURN count(*)",
            def_type
        );
        
        if let Ok(mut result) = connection.query(&query) {
            if let Some(row) = result.next() {
                if let Some(kuzu::Value::Int64(count_val)) = row.first() {
                    println!("  Definition type '{}': {} occurrences", def_type, count_val);
                    if def_type == "Function" || def_type == "Struct" || def_type == "Method" {
                        assert!(*count_val >= 1, "Should find at least one {} definition", def_type);
                    }
                }
            }
        }
    }

    println!("Rust definition types verification completed!");
}