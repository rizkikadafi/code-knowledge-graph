use crate::schema::types::{ColumnDefinition, NodeTable, RelationshipTable};
use std::sync::LazyLock;

// Directory nodes
pub static DIRECTORY_TABLE: LazyLock<NodeTable> = LazyLock::new(|| NodeTable {
    name: "DirectoryNode".to_string(),
    parquet_filename: "directories.parquet".to_string(),
    columns: vec![
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("path"),
        ColumnDefinition::new("absolute_path"),
        ColumnDefinition::new("repository_name"),
        ColumnDefinition::new("name"),
    ],
    primary_key: "id".to_string(),
    import_success_message: "Successfully imported DirectoryNode".to_string(),
    import_error_message: "Failed to import DirectoryNode".to_string(),
});

// File nodes
pub static FILE_TABLE: LazyLock<NodeTable> = LazyLock::new(|| NodeTable {
    name: "FileNode".to_string(),
    parquet_filename: "files.parquet".to_string(),
    columns: vec![
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("path"),
        ColumnDefinition::new("absolute_path"),
        ColumnDefinition::new("language"),
        ColumnDefinition::new("repository_name"),
        ColumnDefinition::new("extension"),
        ColumnDefinition::new("name"),
    ],
    primary_key: "id".to_string(),
    import_success_message: "Successfully imported FileNode".to_string(),
    import_error_message: "Failed to import FileNode".to_string(),
});

// Definition nodes
pub static DEFINITION_TABLE: LazyLock<NodeTable> = LazyLock::new(|| NodeTable {
    name: "DefinitionNode".to_string(),
    parquet_filename: "definitions.parquet".to_string(),
    columns: vec![
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("fqn"),
        ColumnDefinition::new("name"),
        ColumnDefinition::new("definition_type").uint8(),
        ColumnDefinition::new("primary_file_path"),
        ColumnDefinition::new("primary_start_byte").int64(),
        ColumnDefinition::new("primary_end_byte").int64(),
        ColumnDefinition::new("start_line").int32(),
        ColumnDefinition::new("end_line").int32(),
        ColumnDefinition::new("start_col").int32(),
        ColumnDefinition::new("end_col").int32(),
        ColumnDefinition::new("total_locations").int32(),
    ],
    primary_key: "id".to_string(),
    import_success_message: "Successfully imported DefinitionNode".to_string(),
    import_error_message: "Failed to import DefinitionNode".to_string(),
});

// Imported symbol nodes
pub static IMPORTED_SYMBOL_TABLE: LazyLock<NodeTable> = LazyLock::new(|| NodeTable {
    name: "ImportedSymbolNode".to_string(),
    parquet_filename: "imported_symbols.parquet".to_string(),
    columns: vec![
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("import_type").uint8(),
        ColumnDefinition::new("import_path"),
        ColumnDefinition::new("name"),
        ColumnDefinition::new("alias"),
        ColumnDefinition::new("file_path"),
        ColumnDefinition::new("start_byte").int64(),
        ColumnDefinition::new("end_byte").int64(),
        ColumnDefinition::new("start_line").int32(),
        ColumnDefinition::new("end_line").int32(),
        ColumnDefinition::new("start_col").int32(),
        ColumnDefinition::new("end_col").int32(),
    ],
    primary_key: "id".to_string(),
    import_success_message: "Successfully imported ImportedSymbolNode".to_string(),
    import_error_message: "Failed to import ImportedSymbolNode".to_string(),
});

// Node tables
pub static NODE_TABLES: LazyLock<Vec<NodeTable>> = LazyLock::new(|| {
    vec![
        DIRECTORY_TABLE.clone(),
        FILE_TABLE.clone(),
        DEFINITION_TABLE.clone(),
        IMPORTED_SYMBOL_TABLE.clone(),
    ]
});

// Directory relationships (DIR_CONTAINS_DIR + DIR_CONTAINS_FILE)
// Note: Kuzu automatically handles FROM-TO connections, we only need custom properties
pub static DIRECTORY_RELATIONSHIPS: LazyLock<RelationshipTable> =
    LazyLock::new(|| RelationshipTable {
        name: "DIRECTORY_RELATIONSHIPS".to_string(),
        parquet_filename: "directory_to_directory_relationships.parquet".to_string(),
        from_table: None,
        to_table: None, // Polymorphic: can be DirectoryNode or FileNode
        columns: vec![ColumnDefinition::new("type").uint8()],
        from_to_pairs: Some(vec![
            ("DirectoryNode".to_string(), "DirectoryNode".to_string()),
            ("DirectoryNode".to_string(), "FileNode".to_string()),
        ]),
        import_success_message: "Successfully imported directory-to-directory relationships".to_string(),
        import_error_message: "Failed to import directory-to-directory relationships".to_string(),
    });

// File relationships (FILE_DEFINES + FILE_IMPORTS)
// Note: Kuzu automatically handles FROM-TO connections, we only need custom properties
pub static FILE_RELATIONSHIPS: LazyLock<RelationshipTable> = LazyLock::new(|| RelationshipTable {
    name: "FILE_RELATIONSHIPS".to_string(),
    parquet_filename: "directory_to_file_relationships.parquet".to_string(),
    from_table: None,
    to_table: None, // Polymorphic: can be a DefinitionNode or ImportedSymbolNode
    columns: vec![ColumnDefinition::new("type").uint8()],
    from_to_pairs: Some(vec![
        ("FileNode".to_string(), "DefinitionNode".to_string()),
        ("FileNode".to_string(), "ImportedSymbolNode".to_string()),
    ]),
    import_success_message: "Successfully imported file-to-file relationships".to_string(),
    import_error_message: "Failed to import file-to-file relationships".to_string(),
});

// Definition relationships (DEFINES_IMPORTED_SYMBOL, all MODULE_TO_*, CLASS_TO_*, METHOD_*)
// Note: Kuzu automatically handles FROM-TO connections, we only need custom properties
pub static DEFINITION_RELATIONSHIPS: LazyLock<RelationshipTable> =
    LazyLock::new(|| RelationshipTable {
        name: "DEFINITION_RELATIONSHIPS".to_string(),
        parquet_filename: "definition_relationships.parquet".to_string(),
        from_table: None,
        to_table: None, // Polymorphic: can be a DefinitionNode or ImportedSymbolNode
        columns: vec![ColumnDefinition::new("type").uint8()],
        from_to_pairs: Some(vec![
            ("DefinitionNode".to_string(), "DefinitionNode".to_string()),
            (
                "DefinitionNode".to_string(),
                "ImportedSymbolNode".to_string(),
            ),
        ]),
        import_success_message: "Successfully imported definition relationships".to_string(),
        import_error_message: "Failed to import definition relationships".to_string(),
    });

// TODO: Automatically derive this from the RelationshipTable struct, e.g enumerate the from_to_pairs
// // Import file-to-imported-symbol relationships
// let file_to_imported_symbol_file =
//     std::path::Path::new(parquet_dir).join("file_to_imported_symbol_relationships.parquet");
// if file_to_imported_symbol_file.exists() {
//     match transaction_conn.copy_relationships_from_parquet(
//         "FILE_RELATIONSHIPS",
//         file_to_imported_symbol_file.to_str().unwrap(),
//         Some("FileNode"),
//         Some("ImportedSymbolNode"),
//     ) {
//         Ok(_) => info!(
//             "Successfully imported FILE_RELATIONSHIPS (FileNode -> ImportedSymbolNode)"
//         ),
//         Err(e) => warn!(
//             "Failed to import FileNode->ImportedSymbolNode relationships: {}",
//             e
//         ),
//     }
// }

pub static RELATIONSHIP_TABLES: LazyLock<Vec<RelationshipTable>> = LazyLock::new(|| {
    vec![
        DIRECTORY_RELATIONSHIPS.clone(),
        FILE_RELATIONSHIPS.clone(),
        DEFINITION_RELATIONSHIPS.clone(),
    ]
});
