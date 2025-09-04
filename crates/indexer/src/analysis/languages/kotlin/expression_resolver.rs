use parser_core::kotlin::{
    ast::kotlin_fqn_to_string,
    types::{KotlinDefinitionInfo, KotlinDefinitionType, KotlinImportType},
};
use rustc_hash::FxHashMap;

use crate::{
    analysis::{
        languages::kotlin::{kotlin_file::KotlinFile, utils::full_import_path},
        types::{
            DefinitionImportedSymbolRelationship, DefinitionNode, DefinitionRelationship,
            ImportType, ImportedSymbolNode,
        },
    },
    parsing::processor::References,
};

#[derive(Default)]
pub(crate) struct KotlinExpressionResolver {
    /// Relative file path -> file
    files: FxHashMap<String, KotlinFile>,
    /// FQN -> DefinitionNode
    definition_nodes: FxHashMap<String, DefinitionNode>,
    /// Full import path -> imported symbol node
    import_nodes: FxHashMap<String, ImportedSymbolNode>,
}

impl KotlinExpressionResolver {
    pub fn resolve_expressions(
        &self,
        file_path: &str,
        references: &References,
        definition_relationships: &mut Vec<DefinitionRelationship>,
        definition_imported_symbol_relationships: &mut Vec<DefinitionImportedSymbolRelationship>,
    ) {
        if let Some(iterator) = references.iter_kotlin() {
            for reference in iterator {
                todo!()
            }
        }
    }

    pub fn add_file(&mut self, package_name: String, file_path: String) {
        if !self.files.contains_key(&file_path) {
            self.files.insert(
                file_path.clone(),
                KotlinFile::new(package_name.clone(), file_path.clone()),
            );
        } else {
            self.files.get_mut(&file_path).unwrap().package_name = package_name.clone();
        }
    }

    pub fn add_definition(
        &mut self,
        file_path: String,
        definition: KotlinDefinitionInfo,
        definition_node: DefinitionNode,
    ) {
        if !self.files.contains_key(&file_path) {
            self.files.insert(
                file_path.clone(),
                KotlinFile::new_in_unknown_package(file_path.clone()),
            );
        }

        let fqn = kotlin_fqn_to_string(&definition.fqn);
        match definition.definition_type {
            KotlinDefinitionType::Class
            | KotlinDefinitionType::ValueClass
            | KotlinDefinitionType::AnnotationClass
            | KotlinDefinitionType::DataClass
            | KotlinDefinitionType::Enum
            | KotlinDefinitionType::EnumEntry
            | KotlinDefinitionType::Interface
            | KotlinDefinitionType::Object
            | KotlinDefinitionType::CompanionObject
            | KotlinDefinitionType::Constructor
            | KotlinDefinitionType::Function
            | KotlinDefinitionType::Property
            | KotlinDefinitionType::Lambda => {
                self.definition_nodes.insert(fqn.clone(), definition_node);
            }
            _ => {}
        }

        self.files
            .get_mut(&file_path)
            .unwrap()
            .index_definition(&definition);
    }

    pub fn add_import(&mut self, file_path: String, imported_symbol: &ImportedSymbolNode) {
        if !self.files.contains_key(&file_path) {
            self.files.insert(
                file_path.clone(),
                KotlinFile::new_in_unknown_package(file_path.clone()),
            );
        }

        let file = self.files.get_mut(&file_path).unwrap();

        if matches!(
            imported_symbol.import_type,
            ImportType::Kotlin(KotlinImportType::WildcardImport)
        ) {
            file.wildcard_imports
                .insert(imported_symbol.import_path.clone());
            self.import_nodes
                .insert(imported_symbol.import_path.clone(), imported_symbol.clone());
        } else {
            let (name, import_path) = full_import_path(imported_symbol);
            file.imported_symbols.insert(name, import_path.clone());
            self.import_nodes
                .insert(import_path, imported_symbol.clone());
        }
    }
}
