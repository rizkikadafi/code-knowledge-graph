use parser_core::kotlin::ast::kotlin_fqn_to_string;
use parser_core::kotlin::types::KotlinDefinitionInfo;
use parser_core::kotlin::types::KotlinDefinitionMetadata;
use parser_core::kotlin::types::KotlinDefinitionType;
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
    pub super_interfaces: FxHashSet<String>,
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
        match definition.definition_type {
            KotlinDefinitionType::Class
            | KotlinDefinitionType::DataClass
            | KotlinDefinitionType::Enum
            | KotlinDefinitionType::CompanionObject
            | KotlinDefinitionType::Object
            | KotlinDefinitionType::Interface
            | KotlinDefinitionType::AnnotationClass
            | KotlinDefinitionType::ValueClass
            | KotlinDefinitionType::EnumEntry => self.index_class(definition),
            KotlinDefinitionType::Function
            | KotlinDefinitionType::Constructor
            | KotlinDefinitionType::Lambda => self.index_function(definition),
            KotlinDefinitionType::Property
            | KotlinDefinitionType::LocalVariable
            | KotlinDefinitionType::Parameter => self.index_binding(definition),
            _ => (),
        }
    }

    fn index_class(&mut self, definition: &KotlinDefinitionInfo) {
        let (super_class, super_interfaces) = match &definition.metadata {
            Some(KotlinDefinitionMetadata::Class {
                super_class,
                super_interfaces,
            }) => (super_class, super_interfaces),
            _ => (&None, &Vec::new()),
        };

        let class = KotlinClass {
            name: definition.name.clone(),
            fqn: definition.fqn.clone(),
            companion: None,
            super_class: super_class.clone(),
            super_interfaces: super_interfaces.iter().cloned().collect(),
        };

        self.index_scope(definition.fqn.clone(), true);
        self.classes
            .insert(kotlin_fqn_to_string(&definition.fqn), class);
    }

    fn index_function(&mut self, definition: &KotlinDefinitionInfo) {
        let (receiver_type, return_type, init) = match &definition.metadata {
            Some(KotlinDefinitionMetadata::Function {
                receiver,
                return_type,
                init,
            }) => (receiver, return_type, init),
            _ => (&None, &None, &None),
        };

        let function = KotlinFunction {
            name: definition.name.clone(),
            receiver_type: receiver_type.clone(),
            return_type: return_type.clone(),
            init: init.clone(),
        };

        self.index_scope(definition.fqn.clone(), true);
        self.functions
            .insert(kotlin_fqn_to_string(&definition.fqn), function);
    }

    fn index_binding(&mut self, definition: &KotlinDefinitionInfo) {
        let (receiver_type, binding_type, init) = match &definition.metadata {
            Some(KotlinDefinitionMetadata::Field {
                receiver,
                field_type,
                init,
            }) => (receiver, field_type, init),
            Some(KotlinDefinitionMetadata::Parameter { parameter_type }) => {
                (&None, &Some(parameter_type.clone()), &None)
            }
            _ => (&None, &None, &None),
        };

        let binding = KotlinBinding {
            range: (
                definition.range.byte_offset.0 as u64,
                definition.range.byte_offset.1 as u64,
            ),
            receiver_type: receiver_type.clone(),
            binding_type: binding_type.clone(),
            init: init.clone(),
        };

        if matches!(definition.definition_type, KotlinDefinitionType::Property) {
            self.index_scope(definition.fqn.clone(), true);
            self.constants
                .insert(kotlin_fqn_to_string(&definition.fqn), binding.clone());
        } else {
            self.index_scope(definition.fqn.clone(), false);
        }

        if let Some(scope) = self.get_enclosing_scope_mut(definition.fqn.clone()) {
            scope.add_binding(definition.name.clone(), binding);
        }
    }

    fn get_enclosing_scope_mut(&mut self, fqn: KotlinFqn) -> Option<&mut KotlinScopeTree> {
        let mut scope_name = String::new();
        let mut last_known_scope = None;
        for i in 0..fqn.len() {
            if i != 0 {
                scope_name.push('.');
            }

            scope_name.push_str(&fqn[i].node_name);
            if !self.scopes.contains_key(&scope_name) {
                break;
            }

            last_known_scope = Some(scope_name.clone());
        }

        self.scopes.get_mut(last_known_scope.as_ref().unwrap())
    }

    fn index_scope(&mut self, fqn: KotlinFqn, include_self: bool) {
        let mut parent_scope: Option<String> = None;
        let mut scope_name = String::new();

        for i in 0..(if include_self {
            fqn.len()
        } else {
            fqn.len() - 1
        }) {
            let part = &fqn[i];
            scope_name.push_str(&part.node_name);

            if !self.scopes.contains_key(&scope_name) {
                let scope = KotlinScopeTree::new(
                    part.node_name.clone(),
                    scope_name.clone(),
                    (
                        part.range.byte_offset.0 as u64,
                        part.range.byte_offset.1 as u64,
                    ),
                );

                self.scopes.insert(scope_name.clone(), scope);
            }

            if let Some(parent_scope) = parent_scope {
                self.scope_hierarchy
                    .insert(scope_name.clone(), parent_scope.clone());
            }

            parent_scope = Some(scope_name.clone());
            scope_name.push('.');
        }
    }
}
