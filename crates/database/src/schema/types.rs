/// Represents a Kuzu node table definition
#[derive(Debug, Clone)]
pub struct NodeTable {
    pub name: String,
    pub parquet_filename: String,
    pub columns: Vec<ColumnDefinition>,
    pub primary_key: String,
    pub import_success_message: String,
    pub import_error_message: String,
}

// TODO: We're gonna use macros to generate code for querying nodes
// E.g table-level actions like loads will derive FROM the table

// TODO: We'll also just want a node definition... to derive the table from

/// Represents a Kuzu relationship table definition
#[derive(Debug, Clone)]
pub struct RelationshipTable {
    pub name: String,
    pub parquet_filename: String,
    pub from_table: Option<String>,
    pub to_table: Option<String>,
    pub columns: Vec<ColumnDefinition>,
    pub from_to_pairs: Option<Vec<(String, String)>>,
    pub import_success_message: String,
    pub import_error_message: String,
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

impl KuzuDataType {
    pub fn to_string(&self) -> String {
        match self {
            KuzuDataType::String => "STRING".to_string(),
            KuzuDataType::Int32 => "INT32".to_string(),
            KuzuDataType::Int64 => "INT64".to_string(),
            KuzuDataType::UInt32 => "UINT32".to_string(),
            KuzuDataType::UInt8 => "UINT8".to_string(),
            KuzuDataType::Float => "FLOAT".to_string(),
            KuzuDataType::Double => "DOUBLE".to_string(),
            KuzuDataType::Boolean => "BOOLEAN".to_string(),
            KuzuDataType::Date => "DATE".to_string(),
            KuzuDataType::Timestamp => "TIMESTAMP".to_string(),
            KuzuDataType::StringArray => "STRING[]".to_string(),
            KuzuDataType::Int64Array => "INT64[]".to_string(),
        }
    }
}

impl std::fmt::Display for KuzuDataType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.to_string())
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
