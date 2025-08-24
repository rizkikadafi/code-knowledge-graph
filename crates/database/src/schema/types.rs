use arrow::{
    array::{Int32Array, Int64Array, StringArray, UInt8Array, UInt32Array},
    datatypes::{DataType, Field, Schema},
    record_batch::RecordBatch,
};
use std::sync::Arc;

/// Represents a Kuzu node table definition
#[derive(Debug, Clone)]
pub struct NodeTable {
    pub name: &'static str,
    pub parquet_filename: &'static str,
    pub columns: Vec<ColumnDefinition>,
    pub primary_key: &'static str,
}

impl NodeTable {
    pub fn to_arrow_schema(&self) -> Arc<Schema> {
        let nullable = false;
        let fields: Vec<Field> = self
            .columns
            .iter()
            .map(|col| Field::new(&col.name, col.data_type.clone().into(), nullable))
            .collect();
        let schema = Schema::new(fields);
        Arc::new(schema)
    }
}

// TODO: We're gonna use macros to generate code for querying nodes
// E.g table-level actions like loads will derive FROM the table

// TODO: We'll also just want a node definition... to derive the table from

/// Represents a Kuzu relationship table definition
#[derive(Debug, Clone)]
pub struct RelationshipTable {
    pub name: &'static str,
    pub columns: Vec<ColumnDefinition>,
    pub from_to_pairs: Option<Vec<(&'static str, &'static str)>>,
}

// TODO: Same thing for the relationship table

/// Represents a column definition in a table
#[derive(Debug, Clone)]
pub struct ColumnDefinition {
    pub name: String,
    pub data_type: KuzuDataType,
    pub is_primary_key: bool,
}

macro_rules! generate_data_type_methods {
    ($($method_name:ident => $variant:ident),* $(,)?) => {
        $(
            pub fn $method_name(mut self) -> Self {
                self.data_type = KuzuDataType::$variant;
                self
            }
        )*
    };
}

impl ColumnDefinition {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            data_type: KuzuDataType::String,
            is_primary_key: false,
        }
    }

    // generates methods for each data type e.g string(), int32(), etc.
    generate_data_type_methods! {
        string => String,
        int32 => Int32,
        int64 => Int64,
        uint32 => UInt32,
        uint8 => UInt8,
        float => Float,
        double => Double,
        boolean => Boolean,
        date => Date,
        timestamp => Timestamp,
        string_array => StringArray,
        int64_array => Int64Array,
    }

    pub fn primary_key(mut self) -> Self {
        self.is_primary_key = true;
        self
    }
}

/// Kuzu data types
#[derive(Debug, Clone, PartialEq)]
pub enum KuzuDataType {
    String,
    Int32,
    Int64,
    UInt32,
    UInt8,
    Float,
    Double,
    Boolean,
    Date,
    Timestamp,
    StringArray,
    Int64Array,
}

impl From<KuzuDataType> for DataType {
    fn from(data_type: KuzuDataType) -> Self {
        match data_type {
            KuzuDataType::String => DataType::Utf8,
            KuzuDataType::Int32 => DataType::Int32,
            KuzuDataType::Int64 => DataType::Int64,
            KuzuDataType::UInt32 => DataType::UInt32,
            KuzuDataType::UInt8 => DataType::UInt8,
            KuzuDataType::Float => DataType::Float32,
            KuzuDataType::Double => DataType::Float64,
            KuzuDataType::Boolean => DataType::Boolean,
            KuzuDataType::Date => DataType::Date32,
            _ => panic!("Unsupported data type: {}", data_type),
        }
    }
}

impl std::fmt::Display for KuzuDataType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            KuzuDataType::String => write!(f, "STRING"),
            KuzuDataType::Int32 => write!(f, "INT32"),
            KuzuDataType::Int64 => write!(f, "INT64"),
            KuzuDataType::UInt32 => write!(f, "UINT32"),
            KuzuDataType::UInt8 => write!(f, "UINT8"),
            KuzuDataType::Float => write!(f, "FLOAT"),
            KuzuDataType::Double => write!(f, "DOUBLE"),
            KuzuDataType::Boolean => write!(f, "BOOLEAN"),
            KuzuDataType::Date => write!(f, "DATE"),
            KuzuDataType::Timestamp => write!(f, "TIMESTAMP"),
            KuzuDataType::StringArray => write!(f, "STRING[]"),
            KuzuDataType::Int64Array => write!(f, "INT64[]"),
        }
    }
}

/// Schema statistics
#[derive(Debug, Clone)]
pub struct SchemaStats {
    pub total_tables: usize,
    pub node_tables: usize,
    pub relationship_tables: usize,
    pub total_nodes: usize,
    pub total_relationships: usize,
    pub table_names: Vec<String>,
}

impl std::fmt::Display for SchemaStats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Schema Stats: {} tables ({} node, {} rel), {} nodes, {} relationships\nTables: {}",
            self.total_tables,
            self.node_tables,
            self.relationship_tables,
            self.total_nodes,
            self.total_relationships,
            self.table_names.join(", ")
        )
    }
}
