
/// Helper function to determine language from file path
pub fn determine_language_from_path(file_path: &str) -> String {
    if let Some(extension) = std::path::Path::new(file_path)
        .extension()
        .and_then(|e| e.to_str())
    {
        match extension {
            "rs" => "rust",
            "py" => "python",
            "js" | "jsx" => "javascript",
            "ts" | "tsx" => "typescript",
            "java" => "java",
            "kt" | "kts" => "kotlin",
            "rb" => "ruby",
            "go" => "go",
            "c" | "h" => "c",
            "cpp" | "cc" | "cxx" | "hpp" => "cpp",
            "cs" => "csharp",
            "php" => "php",
            "swift" => "swift",
            _ => "unknown",
        }
        .to_string()
    } else {
        "unknown".to_string()
    }
}
