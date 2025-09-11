pub const GET_REFERENCES_TOOL_NAME: &str = "get_references";
pub(in crate::tools::get_references) const GET_REFERENCES_TOOL_DESCRIPTION: &str = "Locate every reference to a given code definition—function, class, etc. across the entire codebase. \
Given a definition name and its file location, this tool identifies all call sites of a function, class, etc. \
Ideal for impact analysis, dependency mapping, and ensuring safe, confident refactoring. \
Use in tandem with search_codebase_definitions: first find the definition, then discover where it's used.";

// Schema field names
pub(in crate::tools::get_references) const DEFINITION_NAME_FIELD: &str = "definition_name";
pub(in crate::tools::get_references) const SURROUNDING_LINES_FIELD: &str = "surrounding_lines";
pub(in crate::tools::get_references) const ABSOLUTE_FILE_PATH_FIELD: &str = "absolute_file_path";
pub(in crate::tools::get_references) const OFFSET_FIELD: &str = "offset";
pub(in crate::tools::get_references) const LIMIT_FIELD: &str = "limit";

// Default values
pub(in crate::tools::get_references) const DEFAULT_SURROUNDING_LINES: i64 = 2;
pub(in crate::tools::get_references) const DEFAULT_OFFSET: i64 = 0;
pub(in crate::tools::get_references) const DEFAULT_LIMIT: i64 = 50;

// Limits
pub(in crate::tools::get_references) const MIN_SURROUNDING_LINES: i64 = 0;
pub(in crate::tools::get_references) const MAX_SURROUNDING_LINES: i64 = 10;
pub(in crate::tools::get_references) const MIN_OFFSET: i64 = 0;
pub(in crate::tools::get_references) const MIN_LIMIT: i64 = 1;
pub(in crate::tools::get_references) const MAX_LIMIT: i64 = 100;
