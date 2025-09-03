use parser_core::kotlin::types::KotlinDefinitionInfo;
use parser_core::kotlin::types::KotlinExpression;
use parser_core::kotlin::types::KotlinFqn;
use rustc_hash::FxHashMap;
use rustc_hash::FxHashSet;

use crate::analysis::languages::kotlin::types::KotlinScopeTree;

#[derive(Debug, Clone)]
pub(crate) struct KotlinBinding {
    pub range: (u64, u64),
    pub receiver_type: Option<String>,
    pub binding_type: Option<String>,
    pub init: Option<KotlinExpression>,
}

#[derive(Debug, Clone)]
pub(crate) struct KotlinFunction {
    pub name: String,
    pub receiver_type: Option<String>,
    pub return_type: Option<String>,
    pub init: Option<KotlinExpression>,
}

#[derive(Debug, Clone)]
pub(crate) struct KotlinClass {
    pub name: String,
    pub fqn: KotlinFqn,
    pub companion: Option<String>,
    pub super_class: Option<String>,
    pub super_types: FxHashSet<String>,
}

pub(crate) struct KotlinFile {
    pub package_name: String,
    pub file_path: String,
    /// Imported symbol -> Full import path (e.g. "Outer" -> "com.example.util.Outer")
    pub imported_symbols: FxHashMap<String, String>,
    /// Imported packages (e.g. "com.example.util.*")
    pub wildcard_imports: FxHashSet<String>,
    /// FQN -> class (Includes enum constants)
    pub classes: FxHashMap<String, KotlinClass>,
    /// FQN -> functions
    pub functions: FxHashMap<String, KotlinFunction>,
    /// FQN -> constants
    pub constants: FxHashMap<String, KotlinBinding>,
    /// FQN -> Scope
    pub scopes: FxHashMap<String, KotlinScopeTree>,
    /// FQN -> parent_scope
    pub scope_hierarchy: FxHashMap<String, String>,
}

impl KotlinFile {
    pub fn new(package_name: String, file_path: String) -> Self {
        Self {
            package_name,
            file_path,
            imported_symbols: FxHashMap::default(),
            wildcard_imports: FxHashSet::default(),
            classes: FxHashMap::default(),
            functions: FxHashMap::default(),
            constants: FxHashMap::default(),
            scopes: FxHashMap::default(),
            scope_hierarchy: FxHashMap::default(),
        }
    }

    pub fn new_in_unknown_package(file_path: String) -> Self {
        Self {
            file_path,
            package_name: String::new(),
            imported_symbols: FxHashMap::default(),
            wildcard_imports: FxHashSet::default(),
            classes: FxHashMap::default(),
            functions: FxHashMap::default(),
            constants: FxHashMap::default(),
            scopes: FxHashMap::default(),
            scope_hierarchy: FxHashMap::default(),
        }
    }

    pub fn index_definition(&mut self, definition: &KotlinDefinitionInfo) {
        todo!()
    }

    fn index_class(&mut self, definition: &KotlinDefinitionInfo) {
        todo!()
    }

    fn index_function(&mut self, definition: &KotlinDefinitionInfo) {
        todo!()
    }

    fn index_binding(&mut self, definition: &KotlinDefinitionInfo) {
        todo!()
    }
}
