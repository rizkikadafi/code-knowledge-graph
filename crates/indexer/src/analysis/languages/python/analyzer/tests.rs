use super::*;
use crate::analysis::AnalysisService;
use crate::parsing::processor::{FileProcessor, FileProcessingResult, ProcessingResult};
use tempfile::TempDir;

fn process_file(path: &std::path::Path, content: &str) -> FileProcessingResult {
    std::fs::write(path, content).expect("failed to write fixture file");
    let processor = FileProcessor::new(path.to_string_lossy().to_string(), content);
    match processor.process() {
        ProcessingResult::Success(result) => result,
        other => panic!("processing failed unexpectedly: {:?}", other),
    }
}

#[test]
fn python_import_usage_links_to_imported_symbol() {
    let temp_dir = TempDir::new().expect("temp dir");
    let repo_path = temp_dir.path();

    let module_a = repo_path.join("module_a.py");
    let module_b = repo_path.join("module_b.py");
    let use_std = repo_path.join("use_std.py");

    let module_a_content = "def provided():\n    pass\n";
    let module_b_content = "from module_a import provided\n\n\nclass Wrapper:\n    def call(self):\n        provided()\n";
    let use_std_content = "from collections import OrderedDict\n\n\ndef make_map():\n    return OrderedDict()\n";

    let module_result = process_file(&module_a, module_a_content);
    let consumer_result = process_file(&module_b, module_b_content);
    let std_result = process_file(&use_std, use_std_content);

    let file_results = vec![module_result, consumer_result, std_result];

    let mut analysis = AnalysisService::new(
        "repo".to_string(),
        repo_path.to_string_lossy().to_string(),
    );

    let graph = analysis
        .analyze_results(&file_results)
        .expect("analysis should succeed");

    let module_usage: Vec<_> = graph
        .definition_imported_symbol_relationships
        .iter()
        .filter(|rel| rel.file_path == "module_b.py")
        .collect();
    assert_eq!(module_usage.len(), 1, "expected a usage of the local import");
    assert_eq!(
        module_usage[0].imported_symbol_location.file_path,
        "module_b.py"
    );
    assert_eq!(module_usage[0].relationship_type, RelationshipType::Calls);

    let std_usage: Vec<_> = graph
        .definition_imported_symbol_relationships
        .iter()
        .filter(|rel| rel.file_path == "use_std.py")
        .collect();
    assert_eq!(std_usage.len(), 1, "expected a usage of the stdlib import");
    assert_eq!(
        std_usage[0].imported_symbol_location.file_path,
        "use_std.py"
    );
    assert_eq!(std_usage[0].relationship_type, RelationshipType::Calls);
}
