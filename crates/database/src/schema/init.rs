use std::sync::LazyLock;
use crate::schema::types::{NodeTable, ColumnDefinition, KuzuDataType, RelationshipTable};

// Directory nodes
pub const DIRECTORY_TABLE: LazyLock<NodeTable> = LazyLock::new(|| NodeTable {
    name: "DirectoryNode".to_string(),
    parquet_filename: "directories.parquet".to_string(),
    columns: vec![
        ColumnDefinition {
            name: "id".to_string(),
            data_type: KuzuDataType::UInt32,
            is_primary_key: true,
        },
        ColumnDefinition {
            name: "path".to_string(),
            data_type: KuzuDataType::String,
            is_primary_key: false,
        },
        ColumnDefinition {
            name: "absolute_path".to_string(),
            data_type: KuzuDataType::String,
            is_primary_key: false,
        },
        ColumnDefinition {
            name: "repository_name".to_string(),
            data_type: KuzuDataType::String,
            is_primary_key: false,
        },
        ColumnDefinition {
            name: "name".to_string(),
            data_type: KuzuDataType::String,
            is_primary_key: false,
        },
    ],
    primary_key: "id".to_string(),
});

// File nodes
pub const FILE_TABLE: LazyLock<NodeTable> = LazyLock::new(|| NodeTable {
    name: "FileNode".to_string(),
    parquet_filename: "files.parquet".to_string(),
    columns: vec![
        ColumnDefinition {
            name: "id".to_string(),
            data_type: KuzuDataType::UInt32,
            is_primary_key: true,
        },
        ColumnDefinition {
            name: "path".to_string(),
            data_type: KuzuDataType::String,
            is_primary_key: false,
        },
        ColumnDefinition {
            name: "absolute_path".to_string(),
            data_type: KuzuDataType::String,
            is_primary_key: false,
        },
        ColumnDefinition {
            name: "language".to_string(),
            data_type: KuzuDataType::String,
            is_primary_key: false,
        },
        ColumnDefinition {
            name: "repository_name".to_string(),
            data_type: KuzuDataType::String,
            is_primary_key: false,
        },
        ColumnDefinition {
            name: "extension".to_string(),
            data_type: KuzuDataType::String,
            is_primary_key: false,
        },
        ColumnDefinition {
            name: "name".to_string(),
            data_type: KuzuDataType::String,
            is_primary_key: false,
        },
    ],
    primary_key: "id".to_string(),
});

// Definition nodes
pub const DEFINITION_TABLE: LazyLock<NodeTable> = LazyLock::new(|| NodeTable {
    name: "DefinitionNode".to_string(),
    parquet_filename: "definitions.parquet".to_string(),
    columns: vec![
        ColumnDefinition {
            name: "id".to_string(),
            data_type: KuzuDataType::UInt32,
            is_primary_key: true,
        },
        ColumnDefinition {
            name: "fqn".to_string(),
            data_type: KuzuDataType::String,
            is_primary_key: false,
        },
        ColumnDefinition {
            name: "name".to_string(),
            data_type: KuzuDataType::String,
            is_primary_key: false,
        },
        ColumnDefinition {
            name: "definition_type".to_string(),
            data_type: KuzuDataType::String,
            is_primary_key: false,
        },
        ColumnDefinition {
            name: "primary_file_path".to_string(),
            data_type: KuzuDataType::String,
            is_primary_key: false,
        },
        ColumnDefinition {
            name: "primary_start_byte".to_string(),
            data_type: KuzuDataType::Int64,
            is_primary_key: false,
        },
        ColumnDefinition {
            name: "primary_end_byte".to_string(),
            data_type: KuzuDataType::Int64,
            is_primary_key: false,
        },
        ColumnDefinition {
            name: "start_line".to_string(),
            data_type: KuzuDataType::Int32,
            is_primary_key: false,
        },
        ColumnDefinition {
            name: "end_line".to_string(),
            data_type: KuzuDataType::Int32,
            is_primary_key: false,
        },
        ColumnDefinition {
            name: "start_col".to_string(),
            data_type: KuzuDataType::Int32,
            is_primary_key: false,
        },
        ColumnDefinition {
            name: "end_col".to_string(),
            data_type: KuzuDataType::Int32,
            is_primary_key: false,
        },
        ColumnDefinition {
            name: "total_locations".to_string(),
            data_type: KuzuDataType::Int32,
            is_primary_key: false,
        },
    ],
    primary_key: "id".to_string(),
});

// Imported symbol nodes
pub const IMPORTED_SYMBOL_TABLE: LazyLock<NodeTable> = LazyLock::new(|| NodeTable {
    name: "ImportedSymbolNode".to_string(),
    parquet_filename: "imported_symbols.parquet".to_string(),
    columns: vec![
        ColumnDefinition {
            name: "id".to_string(),
            data_type: KuzuDataType::UInt32,
            is_primary_key: true,
        },
        ColumnDefinition {
            name: "import_type".to_string(),
            data_type: KuzuDataType::String,
            is_primary_key: false,
        },
        ColumnDefinition {
            name: "import_path".to_string(),
            data_type: KuzuDataType::String,
            is_primary_key: false,
        },
        ColumnDefinition {
            name: "name".to_string(),
            data_type: KuzuDataType::String,
            is_primary_key: false,
        },
        ColumnDefinition {
            name: "alias".to_string(),
            data_type: KuzuDataType::String,
            is_primary_key: false,
        },
        ColumnDefinition {
            name: "file_path".to_string(),
            data_type: KuzuDataType::String,
            is_primary_key: false,
        },
        ColumnDefinition {
            name: "start_byte".to_string(),
            data_type: KuzuDataType::Int64,
            is_primary_key: false,
        },
        ColumnDefinition {
            name: "end_byte".to_string(),
            data_type: KuzuDataType::Int64,
            is_primary_key: false,
        },
        ColumnDefinition {
            name: "start_line".to_string(),
            data_type: KuzuDataType::Int32,
            is_primary_key: false,
        },
        ColumnDefinition {
            name: "end_line".to_string(),
            data_type: KuzuDataType::Int32,
            is_primary_key: false,
        },
        ColumnDefinition {
            name: "start_col".to_string(),
            data_type: KuzuDataType::Int32,
            is_primary_key: false,
        },
        ColumnDefinition {
            name: "end_col".to_string(),
            data_type: KuzuDataType::Int32,
            is_primary_key: false,
        },
    ],
    primary_key: "id".to_string(),
});

// Node tables
pub const NODE_TABLES: LazyLock<Vec<NodeTable>> = LazyLock::new(|| vec![
    DIRECTORY_TABLE.clone(),
    FILE_TABLE.clone(),
    DEFINITION_TABLE.clone(),
    IMPORTED_SYMBOL_TABLE.clone(),
]);



// Directory relationships (DIR_CONTAINS_DIR + DIR_CONTAINS_FILE)
// Note: Kuzu automatically handles FROM-TO connections, we only need custom properties
pub const DIRECTORY_RELATIONSHIPS: LazyLock<RelationshipTable> = LazyLock::new(|| RelationshipTable {
    name: "DIRECTORY_RELATIONSHIPS".to_string(),
    parquet_filename: "directory_to_directory_relationships.parquet".to_string(),
    from_table: None,
    to_table: None, // Polymorphic: can be DirectoryNode or FileNode
    columns: vec![ColumnDefinition {
        name: "type".to_string(),
        data_type: KuzuDataType::UInt8,
        is_primary_key: false,
    }],
    from_to_pairs: Some(vec![
        ("DirectoryNode".to_string(), "DirectoryNode".to_string()),
        ("DirectoryNode".to_string(), "FileNode".to_string()),
    ]),
});

// File relationships (FILE_DEFINES + FILE_IMPORTS)
// Note: Kuzu automatically handles FROM-TO connections, we only need custom properties
pub const FILE_RELATIONSHIPS: LazyLock<RelationshipTable> = LazyLock::new(|| RelationshipTable {
    name: "FILE_RELATIONSHIPS".to_string(),
    parquet_filename: "directory_to_file_relationships.parquet".to_string(),
    from_table: None,
    to_table: None, // Polymorphic: can be a DefinitionNode or ImportedSymbolNode
    columns: vec![ColumnDefinition {
        name: "type".to_string(),
        data_type: KuzuDataType::UInt8,
        is_primary_key: false,
    }],
    from_to_pairs: Some(vec![
        ("FileNode".to_string(), "DefinitionNode".to_string()),
        ("FileNode".to_string(), "ImportedSymbolNode".to_string()),
    ]),
});

// Definition relationships (DEFINES_IMPORTED_SYMBOL, all MODULE_TO_*, CLASS_TO_*, METHOD_*)
// Note: Kuzu automatically handles FROM-TO connections, we only need custom properties
pub const DEFINITION_RELATIONSHIPS: LazyLock<RelationshipTable> = LazyLock::new(|| RelationshipTable {
    name: "DEFINITION_RELATIONSHIPS".to_string(),
    parquet_filename: "definition_relationships.parquet".to_string(),
    from_table: None,
    to_table: None, // Polymorphic: can be a DefinitionNode or ImportedSymbolNode
    columns: vec![ColumnDefinition {
        name: "type".to_string(),
        data_type: KuzuDataType::UInt8,
        is_primary_key: false,
    }],
    from_to_pairs: Some(vec![
        ("DefinitionNode".to_string(), "DefinitionNode".to_string()),
        (
            "DefinitionNode".to_string(),
            "ImportedSymbolNode".to_string(),
        ),
    ]),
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

pub const RELATIONSHIP_TABLES: LazyLock<Vec<RelationshipTable>> = LazyLock::new(|| vec![
    DIRECTORY_RELATIONSHIPS.clone(),
    FILE_RELATIONSHIPS.clone(),
    DEFINITION_RELATIONSHIPS.clone(),
]);