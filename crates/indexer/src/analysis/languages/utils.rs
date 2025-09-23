use crate::analysis::types::DefinitionNode;

impl DefinitionNode {
    pub fn file_path(&self) -> &str {
        self.location.file_path.as_str()
    }
}