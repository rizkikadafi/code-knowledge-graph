use parser_core::kotlin::types::KotlinImportType;

use crate::analysis::types::{DefinitionNode, ImportType, ImportedSymbolNode};

/// Returns the name of the imported symbol and the full import path.
pub(crate) fn full_import_path(import: &ImportedSymbolNode) -> (String, String) {
    let name = match import.import_type {
        ImportType::Kotlin(KotlinImportType::Import) => import
            .identifier
            .as_ref()
            .map(|i| i.name.clone())
            .unwrap_or_default(),
        ImportType::Kotlin(KotlinImportType::AliasedImport) => import
            .identifier
            .as_ref()
            .map(|i| i.alias.clone().unwrap_or_else(|| i.name.clone()))
            .unwrap_or_default(),
        _ => return (String::new(), import.import_path.clone()),
    };

    (name.clone(), format!("{}.{}", import.import_path, name))
}

impl DefinitionNode {
    pub fn file_path(&self) -> String {
        self.location.file_path.clone()
    }
}
