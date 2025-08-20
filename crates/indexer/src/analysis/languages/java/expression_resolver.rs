use std::collections::HashMap;

use database::graph::RelationshipType;
use parser_core::java::{
    ast::java_fqn_to_string,
    types::{JavaDefinitionInfo, JavaExpression, JavaImportType, JavaImportedSymbolInfo},
};

use crate::{
    analysis::{
        languages::java::{
            java_file::{JavaClass, JavaFile},
            utils::full_import_path,
        },
        types::{DefinitionNode, DefinitionRelationship},
    },
    parsing::processor::References,
};

// Resolved expression to a FQN. Can be a type, a method or a class.
#[derive(Debug, Clone)]
pub(crate) struct Resolution {
    pub name: String,
    pub fqn: String,
}

pub(crate) struct ExpressionResolver {
    // Relative file path -> file
    files: HashMap<String, JavaFile>,
    // Package name -> Files
    package_files: HashMap<String, Vec<String>>,
    // FQN -> relative file path
    declaration_files: HashMap<String, String>,
    // FQN -> definition_node
    definition_nodes: HashMap<String, DefinitionNode>,
}

impl Default for ExpressionResolver {
    fn default() -> Self {
        Self::new()
    }
}

impl ExpressionResolver {
    pub fn new() -> Self {
        Self {
            files: HashMap::new(),
            package_files: HashMap::new(),
            declaration_files: HashMap::new(),
            definition_nodes: HashMap::new(),
        }
    }

    pub fn resolve_references(
        &mut self,
        file_path: &str,
        references: &References,
        definition_relationships: &mut Vec<DefinitionRelationship>,
    ) {
        if let Some(java_iterator) = references.iter_java() {
            for reference in java_iterator {
                let range = (
                    reference.range.byte_offset.0 as u64,
                    reference.range.byte_offset.1 as u64,
                );
                let expression = reference.metadata.clone();

                let scope = reference.scope.clone();
                if scope.is_none() {
                    continue;
                }

                let from_definition = self
                    .definition_nodes
                    .get(&java_fqn_to_string(&scope.unwrap()));
                if from_definition.is_none() {
                    continue;
                }

                let from_definition = from_definition.unwrap();
                if let Some(expression) = expression {
                    let mut resolved_calls = Vec::new();
                    self.resolve_expression(file_path, range, &expression, &mut resolved_calls);

                    for resolved_call in resolved_calls {
                        let to_definition = self.definition_nodes.get(&resolved_call.fqn);

                        if let Some(to_definition) = to_definition {
                            definition_relationships.push(DefinitionRelationship {
                                from_file_path: file_path.to_string(),
                                to_file_path: to_definition.location.file_path.clone(),
                                from_definition_fqn: from_definition.fqn.clone(),
                                to_definition_fqn: to_definition.fqn.clone(),
                                from_location: from_definition.location.clone(),
                                to_location: to_definition.location.clone(),
                                relationship_type: RelationshipType::Calls,
                            });
                        }
                    }
                }
            }
        }
    }

    // Resolve an expression and returns the resolved type.
    pub fn resolve_expression(
        &self,
        file_path: &str,
        range: (u64, u64),
        expression: &JavaExpression,
        resolved_calls: &mut Vec<Resolution>,
    ) -> Option<Resolution> {
        match expression {
            JavaExpression::Identifier { name } => {
                self.resolve_identifier_type(file_path, range, name)
            }
            JavaExpression::FieldAccess { target, member } => {
                let target = self.resolve_expression(file_path, range, target, resolved_calls);

                if let Some(target) = target {
                    return self.resolve_field_access(&target, member);
                }

                None
            }
            JavaExpression::MemberMethodCall { target, member } => {
                let target = self.resolve_expression(file_path, range, target, resolved_calls);

                if let Some(target) = target {
                    return self.resolve_method_call(&target, member, resolved_calls);
                }

                None
            }
            JavaExpression::MethodCall { name } => {
                self.resolve_static_method_call(file_path, range, name, resolved_calls)
            }
            JavaExpression::MethodReference { target, member } => {
                let target = self.resolve_expression(file_path, range, target, resolved_calls)?;
                self.resolve_method_call(&target, member, resolved_calls)
            }
            JavaExpression::Index { target } => {
                self.resolve_expression(file_path, range, target, resolved_calls)
            }
            JavaExpression::ObjectCreation { target } => {
                if let Some(java_type) = self.resolve_type(file_path, &target.name) {
                    resolved_calls.push(java_type.clone());
                    return Some(java_type);
                }

                None
            }
            JavaExpression::ArrayCreation { target } => {
                if let Some(java_type) = self.resolve_type(file_path, &target.name) {
                    resolved_calls.push(java_type.clone());
                    return Some(java_type);
                }

                None
            }
            JavaExpression::ArrayItem { target } => {
                self.resolve_expression(file_path, range, target, resolved_calls)
            }
            JavaExpression::This => self.resolve_this_reference(file_path, range),
            JavaExpression::Super => self.resolve_super_reference(file_path, range),
            JavaExpression::ArrayAccess { target } => {
                self.resolve_expression(file_path, range, target, resolved_calls)
            }
            JavaExpression::Literal => None,
        }
    }

    pub fn resolve_method_call(
        &self,
        target: &Resolution,
        member: &str,
        resolved_calls: &mut Vec<Resolution>,
    ) -> Option<Resolution> {
        let relative_path = self.declaration_files.get(target.fqn.as_str())?;
        let file = self.files.get(relative_path)?;

        let class = file.classes.get(target.name.as_str())?;
        self.resolve_method_in_class_hierarchy(class, member, file, relative_path, resolved_calls)
    }

    fn resolve_method_in_class_hierarchy(
        &self,
        class: &Box<JavaClass>,
        member: &str,
        file: &JavaFile,
        file_path: &str,
        resolved_calls: &mut Vec<Resolution>,
    ) -> Option<Resolution> {
        // Look for method in current class
        let method_fqn = format!("{}.{}", java_fqn_to_string(&class.fqn), member);
        if let Some(method) = file.methods.get(&method_fqn) {
            resolved_calls.push(Resolution {
                name: method.name.clone(),
                fqn: method_fqn,
            });

            if let Some(resolution) = self.resolve_type(file_path, &method.return_type) {
                return Some(resolution);
            }
        }

        // Then check all super types recursively
        for super_type in class.super_types.iter() {
            // First check if super type is in the same file
            if let Some(super_class) = file.classes.get(super_type) {
                if let Some(result) = self.resolve_method_in_class_hierarchy(
                    super_class,
                    member,
                    file,
                    file_path,
                    resolved_calls,
                ) {
                    return Some(result);
                }
                continue;
            }

            // Check if super type is in imported symbols
            if let Some(import_path) = file.imported_symbols.get(super_type) {
                if let Some(super_file_path) = self.declaration_files.get(import_path) {
                    let super_file = self.files.get(super_file_path)?;
                    if let Some(super_class) = super_file.classes.get(super_type)
                        && let Some(result) = self.resolve_method_in_class_hierarchy(
                            super_class,
                            member,
                            super_file,
                            super_file_path,
                            resolved_calls,
                        ) {
                            return Some(result);
                        }
                }
                continue;
            }

            // Check wildcard imports for the super type
            for import_path in file.wildward_imports.iter() {
                if let Some(file_paths) = self.package_files.get(import_path) {
                    for imported_path in file_paths {
                        let imported_file = self.files.get(imported_path)?;
                        if let Some(super_class) = imported_file.classes.get(super_type)
                            && let Some(result) = self.resolve_method_in_class_hierarchy(
                                super_class,
                                member,
                                imported_file,
                                imported_path,
                                resolved_calls,
                            ) {
                                return Some(result);
                            }
                    }
                }
            }
        }

        None
    }

    fn resolve_static_method_call(
        &self,
        file_path: &str,
        range: (u64, u64),
        name: &str,
        resolved_calls: &mut Vec<Resolution>,
    ) -> Option<Resolution> {
        let file = self.files.get(file_path)?;
        let scope = file.get_scope_at_offset(range.0)?;

        // Find the enclosing class to look for the method
        let class_name = scope.name.split('.').next_back()?;
        let class = file.classes.get(class_name)?;

        // Look for method in current class and its hierarchy
        self.resolve_method_in_class_hierarchy(class, name, file, file_path, resolved_calls)
    }

    fn resolve_this_reference(&self, file_path: &str, range: (u64, u64)) -> Option<Resolution> {
        let file = self.files.get(file_path)?;
        let class = file.get_class_at_offset(range.0)?;

        Some(Resolution {
            name: class.name.clone(),
            fqn: java_fqn_to_string(&class.fqn),
        })
    }

    fn resolve_super_reference(&self, file_path: &str, range: (u64, u64)) -> Option<Resolution> {
        let file = self.files.get(file_path)?;
        let class = file.get_class_at_offset(range.0)?;

        // TODO: Split in parser
        // Return the first super type (in Java, there's only one direct superclass)
        let super_type = class.super_types.iter().next()?;

        // Try to resolve the super type
        self.resolve_type(file_path, super_type)
    }

    pub fn resolve_field_access(&self, target: &Resolution, member: &str) -> Option<Resolution> {
        let relative_path = self.declaration_files.get(target.fqn.as_str())?;
        let file = self.files.get(relative_path)?;

        let class = file.classes.get(target.name.as_str())?;
        self.resolve_field_in_class_hierarchy(class, member, file, relative_path)
    }

    fn resolve_field_in_class_hierarchy(
        &self,
        class: &Box<JavaClass>,
        member: &str,
        file: &JavaFile,
        file_path: &str,
    ) -> Option<Resolution> {
        // Check in current class first
        let scope = file.get_scope_by_fqn(&class.fqn)?;
        if let Some(binding) = scope.definition_map.unique_definitions.get(member) {
            // A field is always typed in Java
            if let Some(binding_type) = &binding.java_type {
                return self.resolve_type(file_path, binding_type);
            }
        }

        // Then check all super types recursively
        for super_type in class.super_types.iter() {
            // First check if super type is in the same file
            if let Some(super_class) = file.classes.get(super_type) {
                if let Some(result) =
                    self.resolve_field_in_class_hierarchy(super_class, member, file, file_path)
                {
                    return Some(result);
                }
                continue;
            }

            // Check if super type is in imported symbols
            if let Some(import_path) = file.imported_symbols.get(super_type) {
                if let Some(super_file_path) = self.declaration_files.get(import_path) {
                    let super_file = self.files.get(super_file_path)?;
                    if let Some(super_class) = super_file.classes.get(super_type)
                        && let Some(result) = self.resolve_field_in_class_hierarchy(
                            super_class,
                            member,
                            super_file,
                            super_file_path,
                        ) {
                            return Some(result);
                        }
                }
                continue;
            }

            // Check wildcard imports for the super type
            for import_path in file.wildward_imports.iter() {
                if let Some(file_paths) = self.package_files.get(import_path) {
                    for imported_path in file_paths {
                        let imported_file = self.files.get(imported_path)?;
                        if let Some(super_class) = imported_file.classes.get(super_type)
                            && let Some(result) = self.resolve_field_in_class_hierarchy(
                                super_class,
                                member,
                                imported_file,
                                imported_path,
                            ) {
                                return Some(result);
                            }
                    }
                }
            }
        }

        None
    }

    pub fn resolve_identifier_type(
        &self,
        file_path: &str,
        range: (u64, u64),
        name: &str,
    ) -> Option<Resolution> {
        let file = self.files.get(file_path).unwrap();
        let file_scope = file.get_scope_at_offset(range.0);

        // Look up through the scope hierarchy to find the correct binding
        let mut current_scope = file_scope;
        while let Some(scope) = current_scope {
            // Check unique definitions first
            if let Some(binding) = scope.definition_map.unique_definitions.get(name) {
                // Resolve binding type
                if let Some(binding_type) = &binding.java_type {
                    return self.resolve_type(file_path, binding_type);
                } else if let Some(init) = &binding.init {
                    return self.resolve_expression(file_path, range, init, &mut Vec::new());
                }
            }

            // Then check duplicated definitions
            if let Some(bindings) = scope.definition_map.duplicated_definitions.get(name) {
                for binding in bindings {
                    if binding.range.0 <= range.0 && binding.range.1 >= range.1 {
                        if let Some(binding_type) = &binding.java_type {
                            return self.resolve_type(file_path, binding_type);
                        } else if let Some(init) = &binding.init {
                            return self.resolve_expression(
                                file_path,
                                range,
                                init,
                                &mut Vec::new(),
                            );
                        }
                    }
                }
            }

            // Move up to parent scope
            if let Some(parent_scope_name) = file.scope_hierarchy.get(&scope.name) {
                current_scope = file.scopes.get(parent_scope_name);
            } else {
                current_scope = None;
            }
        }

        None
    }

    pub fn resolve_type(&self, file_path: &str, type_name: &str) -> Option<Resolution> {
        // TODO: Not efficient, we should have already split the name by then.
        let type_name = type_name.split('.').next_back()?;
        let file = self.files.get(file_path).unwrap();

        // Try to resolve type in the same file
        if let Some(class) = file.classes.get(type_name) {
            return Some(Resolution {
                name: class.name.clone(),
                fqn: java_fqn_to_string(&class.fqn),
            });
        }

        // Look at the imported symbols
        if let Some(import_path) = file.imported_symbols.get(type_name)
            && let Some(definition_node) = self.definition_nodes.get(import_path) {
                return Some(Resolution {
                    name: definition_node.name.clone(),
                    fqn: definition_node.fqn.clone(),
                });
            }

        // Look at the wildward imports
        for import_path in file.wildward_imports.iter() {
            if let Some(file_paths) = self.package_files.get(import_path) {
                for file_path in file_paths {
                    if let Some(class) = self.files.get(file_path).unwrap().classes.get(type_name) {
                        return Some(Resolution {
                            name: class.name.clone(),
                            fqn: java_fqn_to_string(&class.fqn),
                        });
                    }
                }
            }
        }

        // Look at all the files in the same package
        if let Some(file_paths) = self.package_files.get(&file.package_name) {
            for file_path in file_paths {
                if let Some(class) = self.files.get(file_path).unwrap().classes.get(type_name) {
                    return Some(Resolution {
                        name: class.name.clone(),
                        fqn: java_fqn_to_string(&class.fqn),
                    });
                }
            }
        }

        None
    }

    pub fn add_file(&mut self, package_name: String, file_path: String) {
        if !self.files.contains_key(&file_path) {
            self.files
                .insert(file_path.clone(), JavaFile::new(package_name.clone()));
        } else {
            self.files.get_mut(&file_path).unwrap().package_name = package_name.clone();
        }

        self.package_files
            .entry(package_name)
            .or_default()
            .push(file_path.clone());
    }

    pub fn add_definition(
        &mut self,
        file_path: String,
        definition: JavaDefinitionInfo,
        definition_node: DefinitionNode,
    ) {
        if !self.files.contains_key(&file_path) {
            self.files
                .insert(file_path.clone(), JavaFile::new_in_unknown_package());
        }

        let fqn = java_fqn_to_string(&definition.fqn);

        self.declaration_files
            .insert(fqn.clone(), file_path.clone());
        self.definition_nodes.insert(fqn, definition_node);

        self.files
            .get_mut(&file_path)
            .unwrap()
            .index_definition(definition);
    }

    pub fn add_import(&mut self, file_path: String, imported_symbol: &JavaImportedSymbolInfo) {
        if !self.files.contains_key(&file_path) {
            self.files
                .insert(file_path.clone(), JavaFile::new_in_unknown_package());
        }

        let file = self.files.get_mut(&file_path).unwrap();

        if matches!(imported_symbol.import_type, JavaImportType::WildcardImport) {
            file.wildward_imports
                .insert(imported_symbol.import_path.clone());
        } else {
            file.imported_symbols
                .insert(full_import_path(imported_symbol), file_path.clone());
        }
    }
}
