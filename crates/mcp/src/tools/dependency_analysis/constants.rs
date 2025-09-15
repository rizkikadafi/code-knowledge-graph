pub const DEPENDENCY_ANALYSIS_TOOL_NAME: &str = "dependency_analysis";
pub const DEPENDENCY_ANALYSIS_TOOL_DESCRIPTION: &str = r#"Analyze external package dependencies by import path across the project and return:

- Imports that match the requested packages (with file locations)
- Calling references to those imports (with code blocks around reference ranges)

Behavior:
- Input is an array of package candidates. Each candidate may include import path, name, alias, and optional file filters. The tool performs loose matching: if name or alias is absent, it will match by import path only; if only a partial path is provided, it performs substring matching.
- Results are grouped similar to repo_map output: by file for imports and by definition-reference blocks for references, formatted compactly inside a single <definitions> block.
- Pagination is not supported currently; limit defaults are tuned to capture typical results.

Schema summary:
- project_absolute_path: absolute path to the project root
- packages: array of { import_path: string, name?: string, alias?: string, files?: string[] }

Examples:
{
  "project_absolute_path": "/project/root",
  "packages": [
    { "import_path": "react", "name": "React" },
    { "import_path": "@vue/runtime-core" }
  ]
}
"#;
