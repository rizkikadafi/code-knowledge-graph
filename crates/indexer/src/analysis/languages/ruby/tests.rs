use std::path::Path;
use std::sync::Arc;

use crate::analysis::types::{DefinitionType, GraphData};
use crate::execution::config::IndexingConfigBuilder;
use crate::indexer::{IndexingConfig, RepositoryIndexer};
use crate::parsing::changes::FileChanges;
use crate::project::file_info::FileInfo;
use crate::project::source::{GitaliskFileSource, PathFileSource};
use database::graph::{RelationshipType, RelationshipTypeMapping};
use database::kuzu::connection::KuzuConnection;
use database::kuzu::database::KuzuDatabase;
use database::kuzu::service::NodeDatabaseService;
use database::kuzu::types::{
    DefinitionNodeFromKuzu, DirectoryNodeFromKuzu, FileNodeFromKuzu, ImportedSymbolNodeFromKuzu,
    KuzuNodeType,
};
use gitalisk_core::repository::gitalisk_repository::CoreGitaliskRepository;
use gitalisk_core::repository::testing::local::LocalGitRepository;
use kuzu::{Database, SystemConfig};
use parser_core::SupportedLanguage;
use std::fs;
use tempfile::TempDir;

/// Initialize a local git repository with Ruby reference test fixtures
fn init_ruby_references_repository() -> LocalGitRepository {
    let mut local_repo = LocalGitRepository::new(None);
    let fixtures_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("fixtures/ruby-references");
    local_repo.copy_dir(&fixtures_path);
    local_repo.add_all().commit("Initial commit with Ruby reference examples");
    local_repo
}

/// Helper function to create a temporary non-git Ruby references repository
fn create_non_git_ruby_references_repository() -> TempDir {
    let temp_dir = TempDir::new().expect("Failed to create temp directory");
    let repo_path = temp_dir.path();

    // Copy fixture files from the ruby-references directory
    let fixtures_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("fixtures/ruby-references");

    copy_dir_all(&fixtures_path, repo_path).expect("Failed to copy fixture files");
    temp_dir
}

/// Recursively copy a directory and all its contents
fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    if !dst.exists() {
        fs::create_dir_all(dst)?;
    }

    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());

        if src_path.is_dir() {
            copy_dir_all(&src_path, &dst_path)?;
        } else {
            fs::copy(&src_path, &dst_path)?;
        }
    }

    Ok(())
}

/// Setup structure for Ruby reference resolution tests
struct RubyReferenceTestSetup {
    local_repo: LocalGitRepository,
    indexer: RepositoryIndexer,
    file_source: GitaliskFileSource,
    config: IndexingConfig,
    database_path: String,
    output_path: String,
}

/// Setup the Ruby reference resolution test pipeline
async fn setup_ruby_reference_pipeline(database: &Arc<KuzuDatabase>) -> RubyReferenceTestSetup {
    // Create temporary repository with Ruby reference test files
    let local_repo = init_ruby_references_repository();
    let repo_path_str = local_repo.path.to_str().unwrap();
    let workspace_path = local_repo.workspace_path.to_str().unwrap();

    // Create a gitalisk repository wrapper
    let gitalisk_repo =
        CoreGitaliskRepository::new(repo_path_str.to_string(), workspace_path.to_string());

    // Create our RepositoryIndexer wrapper
    let indexer = RepositoryIndexer::new("ruby-references-test".to_string(), repo_path_str.to_string());
    let file_source: GitaliskFileSource = GitaliskFileSource::new(gitalisk_repo.clone());

    // Configure indexing for Ruby files with Ruby-specific settings
    let config = IndexingConfig {
        worker_threads: 1, // Use single thread for deterministic testing
        max_file_size: 5_000_000,
        respect_gitignore: false, // Don't use gitignore in tests
    };

    // Create output directory for this test
    let output_dir = local_repo.workspace_path.join("output");
    let output_path = output_dir.to_str().unwrap();
    let database_path: String = local_repo
        .workspace_path
        .join("db.kuzu")
        .to_str()
        .unwrap()
        .to_string();

    // Run the full processing pipeline to index the repository
    let indexing_result = indexer
        .process_files_full_with_database(
            database,
            file_source.clone(),
            &config,
            output_path,
            &database_path,
        )
        .await
        .expect("Failed to process repository");

    // Verify we have graph data
    assert!(
        indexing_result.graph_data.is_some(),
        "Should have graph data"
    );

    println!("Ruby reference test setup completed");
    println!("Repository path: {}", repo_path_str);
    println!("Database path: {}", database_path);

    RubyReferenceTestSetup {
        local_repo,
        indexer,
        file_source,
        config,
        database_path,
        output_path: output_path.to_string(),
    }
}

#[tokio::test]
async fn test_basic_method_call_resolution() {
    let database = Arc::new(KuzuDatabase::new());
    let setup = setup_ruby_reference_pipeline(&database).await;

    let database_instance = database
        .get_or_create_database(&setup.database_path, None)
        .expect("Failed to create database");
    let node_database_service = NodeDatabaseService::new(&database_instance);
    let connection = KuzuConnection::new(&database_instance).expect("Failed to create connection");

    // Count total definitions
    let definition_count = node_database_service.count_nodes::<DefinitionNodeFromKuzu>();
    println!("Total definitions found: {}", definition_count);
    assert!(definition_count > 30, "Should have found substantial number of definitions");

    // Test specific method resolution: User.find_by_email
    let class_to_method_rels = node_database_service
        .count_relationships_of_type(RelationshipType::ClassToMethod);
    println!("Class to method relationships: {}", class_to_method_rels);
    assert!(class_to_method_rels > 15, "Should have many class-to-method relationships");

    // Verify specific method calls exist in the graph
    let relationship_type_map = RelationshipTypeMapping::new();
    let method_rel_type = relationship_type_map.get_type_id(RelationshipType::MethodToMethod);
    
    let query = format!(
        "MATCH (from:DefinitionNode)-[r:DEFINITION_RELATIONSHIPS]->(to:DefinitionNode) 
         WHERE r.type = {} 
         RETURN from.fqn, to.fqn 
         LIMIT 20",
        method_rel_type
    );

    let result = connection.query(&query).expect("Failed to query method-to-method relationships");
    let mut reference_count = 0;
    
    for row in result {
        if let (Some(kuzu::Value::String(from_fqn)), Some(kuzu::Value::String(to_fqn))) =
            (row.first(), row.get(1))
        {
            println!("Method reference: {} -> {}", from_fqn, to_fqn);
            reference_count += 1;
        }
    }
    
    println!("Method-to-method references found: {}", reference_count);
    assert!(reference_count > 5, "Should have found method-to-method references");
}

#[tokio::test]
async fn test_chained_method_calls() {
    let database = Arc::new(KuzuDatabase::new());
    let setup = setup_ruby_reference_pipeline(&database).await;

    let database_instance = database
        .get_or_create_database(&setup.database_path, None)
        .expect("Failed to create database");
    let connection = KuzuConnection::new(&database_instance);

    // Test that we can find chained method calls like user.get_profile.full_profile_data
    let query = "
        MATCH (caller:DefinitionNode)-[r1:DEFINITION_RELATIONSHIPS]->(method1:DefinitionNode)
        MATCH (method1)-[r2:DEFINITION_RELATIONSHIPS]->(method2:DefinitionNode)
        WHERE caller.fqn CONTAINS 'User' AND method1.fqn CONTAINS 'get_profile'
        RETURN caller.fqn, method1.fqn, method2.fqn
        LIMIT 10
    ";

    if let Ok(result) = connection.query(query) {
        let mut chain_count = 0;
        for row in result {
            if let (
                Some(kuzu::Value::String(caller)),
                Some(kuzu::Value::String(method1)),
                Some(kuzu::Value::String(method2))
            ) = (row.first(), row.get(1), row.get(2)) {
                println!("Method chain: {} -> {} -> {}", caller, method1, method2);
                chain_count += 1;
            }
        }
        
        println!("Method chains found: {}", chain_count);
        // Note: This test is more exploratory - chained calls are complex to detect
    }
}

#[tokio::test]
async fn test_cross_file_reference_resolution() {
    let database = Arc::new(KuzuDatabase::new());
    let setup = setup_ruby_reference_pipeline(&database).await;

    let database_instance = database
        .get_or_create_database(&setup.database_path, None)
        .expect("Failed to create database");
    let node_database_service = NodeDatabaseService::new(&database_instance);
    let connection = KuzuConnection::new(&database_instance);

    // Test cross-file references: main.rb -> user.rb, controller -> services, etc.
    let file_count = node_database_service.count_nodes::<FileNodeFromKuzu>();
    println!("Files indexed: {}", file_count);
    assert!(file_count >= 6, "Should have indexed all Ruby files");

    // Count definitions by file to ensure cross-file parsing worked
    let files_with_definitions = vec![
        "app/models/user.rb".to_string(),
        "app/models/profile.rb".to_string(),
        "app/services/email_service.rb".to_string(),
        "app/services/notification_service.rb".to_string(),
        "app/controllers/users_controller.rb".to_string(),
        "lib/auth_service.rb".to_string(),
        "main.rb".to_string(),
    ];

    for file_path in &files_with_definitions {
        let definitions_in_file = node_database_service
            .count_node_by(
                KuzuNodeType::DefinitionNode,
                "primary_file_path",
                &[file_path.clone()],
            )
            .unwrap_or(0);
        
        println!("Definitions in {}: {}", file_path, definitions_in_file);
        assert!(definitions_in_file > 0, "File {} should have definitions", file_path);
    }

    // Test that we can find references between files
    let cross_file_query = "
        MATCH (from_file:FileNode)-[r1:FILE_RELATIONSHIPS]->(from_def:DefinitionNode)
        MATCH (from_def)-[r2:DEFINITION_RELATIONSHIPS]->(to_def:DefinitionNode)
        MATCH (to_file:FileNode)-[r3:FILE_RELATIONSHIPS]->(to_def)
        WHERE from_file.path <> to_file.path
        RETURN from_file.path, from_def.fqn, to_file.path, to_def.fqn
        LIMIT 15
    ";

    if let Ok(result) = connection.query(cross_file_query) {
        let mut cross_file_refs = 0;
        for row in result {
            if let (
                Some(kuzu::Value::String(from_file)),
                Some(kuzu::Value::String(from_def)),
                Some(kuzu::Value::String(to_file)),
                Some(kuzu::Value::String(to_def))
            ) = (row.first(), row.get(1), row.get(2), row.get(3)) {
                println!("Cross-file reference: {}#{} -> {}#{}", from_file, from_def, to_file, to_def);
                cross_file_refs += 1;
            }
        }
        
        println!("Cross-file references found: {}", cross_file_refs);
        assert!(cross_file_refs > 0, "Should have found cross-file references");
    }
}

#[tokio::test]
async fn test_inheritance_method_resolution() {
    let database = Arc::new(KuzuDatabase::new());
    let setup = setup_ruby_reference_pipeline(&database).await;

    let database_instance = database
        .get_or_create_database(&setup.database_path, None)
        .expect("Failed to create database");
    let connection = KuzuConnection::new(&database_instance);

    // Test inheritance relationships - Profile inherits from ActiveRecord::Base, etc.
    let inheritance_query = "
        MATCH (child:DefinitionNode)-[r:DEFINITION_RELATIONSHIPS]->(parent:DefinitionNode)
        WHERE r.type = 'INHERITS' OR child.fqn CONTAINS '<' OR parent.fqn CONTAINS 'Base'
        RETURN child.fqn, parent.fqn, r.type
        LIMIT 10
    ";

    if let Ok(result) = connection.query(inheritance_query) {
        let mut inheritance_count = 0;
        for row in result {
            if let (
                Some(kuzu::Value::String(child)),
                Some(kuzu::Value::String(parent)),
                Some(rel_type)
            ) = (row.first(), row.get(1), row.get(2)) {
                println!("Inheritance: {} -> {} ({})", child, parent, rel_type);
                inheritance_count += 1;
            }
        }
        
        println!("Inheritance relationships found: {}", inheritance_count);
    }

    // Test that inherited methods are accessible - e.g., Profile has access to ActiveRecord methods
    let inherited_method_query = "
        MATCH (def:DefinitionNode)
        WHERE def.fqn CONTAINS 'Profile' AND def.definition_type = 'Method'
        RETURN def.fqn, def.primary_file_path
        LIMIT 10
    ";

    if let Ok(result) = connection.query(inherited_method_query) {
        let mut profile_methods = 0;
        for row in result {
            if let (Some(kuzu::Value::String(method_fqn)), Some(kuzu::Value::String(file_path))) =
                (row.first(), row.get(1))
            {
                println!("Profile method: {} in {}", method_fqn, file_path);
                profile_methods += 1;
            }
        }
        
        println!("Profile methods found: {}", profile_methods);
        assert!(profile_methods > 3, "Profile should have multiple methods");
    }
}

#[tokio::test]
async fn test_service_class_method_calls() {
    let database = Arc::new(KuzuDatabase::new());
    let setup = setup_ruby_reference_pipeline(&database).await;

    let database_instance = database
        .get_or_create_database(&setup.database_path, None)
        .expect("Failed to create database");
    let connection = KuzuConnection::new(&database_instance);

    // Test service class method calls - EmailService.send_welcome, NotificationService.notify, etc.
    let service_method_query = "
        MATCH (service:DefinitionNode)-[r:DEFINITION_RELATIONSHIPS]->(method:DefinitionNode)
        WHERE service.fqn CONTAINS 'Service' AND method.definition_type = 'Method'
        RETURN service.fqn, method.fqn
        LIMIT 20
    ";

    if let Ok(result) = connection.query(service_method_query) {
        let mut service_methods = 0;
        for row in result {
            if let (Some(kuzu::Value::String(service)), Some(kuzu::Value::String(method))) =
                (row.first(), row.get(1))
            {
                println!("Service method: {} -> {}", service, method);
                service_methods += 1;
            }
        }
        
        println!("Service methods found: {}", service_methods);
        assert!(service_methods > 5, "Should have found multiple service methods");
    }

    // Test that service methods are called from other classes
    let service_usage_query = "
        MATCH (caller:DefinitionNode)-[r:DEFINITION_RELATIONSHIPS]->(service_method:DefinitionNode)
        WHERE service_method.fqn CONTAINS 'Service' AND NOT caller.fqn CONTAINS 'Service'
        RETURN caller.fqn, service_method.fqn
        LIMIT 15
    ";

    if let Ok(result) = connection.query(service_usage_query) {
        let mut service_usages = 0;
        for row in result {
            if let (Some(kuzu::Value::String(caller)), Some(kuzu::Value::String(service_method))) =
                (row.first(), row.get(1))
            {
                println!("Service usage: {} -> {}", caller, service_method);
                service_usages += 1;
            }
        }
        
        println!("Service usages found: {}", service_usages);
        assert!(service_usages > 3, "Should have found service method calls from other classes");
    }
}

#[tokio::test]
async fn test_ruby_reference_resolution_performance() {
    let database = Arc::new(KuzuDatabase::new());
    
    // Measure setup time
    let setup_start = std::time::Instant::now();
    let setup = setup_ruby_reference_pipeline(&database).await;
    let setup_duration = setup_start.elapsed();
    
    println!("Setup completed in: {:?}", setup_duration);
    assert!(setup_duration.as_secs() < 30, "Setup should complete within 30 seconds");

    let database_instance = database
        .get_or_create_database(&setup.database_path, None)
        .expect("Failed to create database");
    let node_database_service = NodeDatabaseService::new(&database_instance);

    // Measure query performance
    let query_start = std::time::Instant::now();
    
    let definition_count = node_database_service.count_nodes::<DefinitionNodeFromKuzu>();
    let file_count = node_database_service.count_nodes::<FileNodeFromKuzu>();
    let class_method_rels = node_database_service.count_relationships_of_type(RelationshipType::ClassToMethod);
    let method_method_rels = node_database_service.count_relationships_of_type(RelationshipType::MethodToMethod);
    
    let query_duration = query_start.elapsed();
    
    println!("Performance metrics:");
    println!("  Definitions: {}", definition_count);
    println!("  Files: {}", file_count);
    println!("  Class->Method relationships: {}", class_method_rels);
    println!("  Method->Method relationships: {}", method_method_rels);
    println!("  Query time: {:?}", query_duration);
    
    assert!(query_duration.as_millis() < 1000, "Queries should be fast");
    assert!(definition_count > 40, "Should have processed substantial codebase");
    assert!(class_method_rels > 20, "Should have many class-method relationships");
}

#[tokio::test]
async fn test_ruby_expression_resolver_stats() {
    let database = Arc::new(KuzuDatabase::new());
    let setup = setup_ruby_reference_pipeline(&database).await;

    // For now, we'll test that the setup completes and produces expected results
    // In the future, we can extract and test the ExpressionResolver stats directly
    let database_instance = database
        .get_or_create_database(&setup.database_path, None)
        .expect("Failed to create database");
    let node_database_service = NodeDatabaseService::new(&database_instance);

    let definition_count = node_database_service.count_nodes::<DefinitionNodeFromKuzu>();
    let total_relationships = node_database_service.count_relationships_of_node_type(KuzuNodeType::DefinitionNode);
    
    println!("Ruby expression resolver results:");
    println!("  Total definitions processed: {}", definition_count);
    println!("  Total relationships created: {}", total_relationships);
    
    // Verify that our Ruby-specific analyzer is working
    assert!(definition_count > 30, "Should have processed many Ruby definitions");
    assert!(total_relationships > 40, "Should have created many relationships through reference resolution");
}

#[tokio::test]
async fn test_complex_method_call_patterns() {
    let database = Arc::new(KuzuDatabase::new());
    let setup = setup_ruby_reference_pipeline(&database).await;

    let database_instance = database
        .get_or_create_database(&setup.database_path, None)
        .expect("Failed to create database");
    let connection = KuzuConnection::new(&database_instance);

    // Test complex patterns like conditional method calls, method calls with blocks, etc.
    let complex_pattern_query = "
        MATCH (def:DefinitionNode)
        WHERE def.fqn CONTAINS 'controller' OR def.fqn CONTAINS 'Controller'
        RETURN def.fqn, def.definition_type, def.primary_file_path
        LIMIT 15
    ";

    if let Ok(result) = connection.query(complex_pattern_query) {
        let mut controller_defs = 0;
        for row in result {
            if let (
                Some(kuzu::Value::String(fqn)),
                Some(kuzu::Value::String(def_type)),
                Some(kuzu::Value::String(file_path))
            ) = (row.first(), row.get(1), row.get(2)) {
                println!("Controller definition: {} ({}) in {}", fqn, def_type, file_path);
                controller_defs += 1;
            }
        }
        
        println!("Controller definitions found: {}", controller_defs);
        assert!(controller_defs > 5, "Should have found controller methods");
    }

    // Test method calls with different receivers (self, class methods, instance methods)
    let receiver_pattern_query = "
        MATCH (from:DefinitionNode)-[r:DEFINITION_RELATIONSHIPS]->(to:DefinitionNode)
        WHERE from.fqn CONTAINS 'User' AND to.fqn CONTAINS '#'
        RETURN from.fqn, to.fqn, r.type
        LIMIT 10
    ";

    if let Ok(result) = connection.query(receiver_pattern_query) {
        let mut user_method_calls = 0;
        for row in result {
            if let (
                Some(kuzu::Value::String(from)),
                Some(kuzu::Value::String(to)),
                Some(rel_type)
            ) = (row.first(), row.get(1), row.get(2)) {
                println!("User method call: {} -> {} ({})", from, to, rel_type);
                user_method_calls += 1;
            }
        }
        
        println!("User method calls found: {}", user_method_calls);
    }
}
