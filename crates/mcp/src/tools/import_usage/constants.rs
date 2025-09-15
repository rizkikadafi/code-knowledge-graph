pub const IMPORT_USAGE_TOOL_NAME: &str = "import_usage";
pub const IMPORT_USAGE_TOOL_DESCRIPTION: &str = r#"Analyze import usages across the project.

- Returns imports that match the requested paths (with file/line locations)
- Returns usages (call/reference sites) grouped by file with code snippets

Behavior:
- Input is an array of import candidates. Each candidate includes import_path, and may include name, alias, and optional file filters.
- Matching is exact by import_path (case-insensitive). If name is missing, references are resolved by import path only.
- Output groups data per file with <path>, <imports> (flat lines), and <usages> (flat lines with snippets).

Schema summary:
- project_absolute_path: absolute path to the project root
- packages: array of { import_path: string, name?: string, alias?: string, relative_paths?: string[] }
- page?: number, page_size?: number (pagination)

Examples:
{
  "project_absolute_path": "/project/root",
  "packages": [
    { "import_path": "react", "name": "React", "relative_paths": ["src/"] },
    { "import_path": "@vue/runtime-core" }
  ],
  "page": 1,
  "page_size": 50
}
"#;

pub const DEFAULT_PAGE: u64 = 1;
pub const DEFAULT_PAGE_SIZE: u64 = 50;
pub const MAX_PAGE_SIZE: u64 = 1000;
pub const FILE_READ_TIMEOUT_SECONDS: u64 = 10;
