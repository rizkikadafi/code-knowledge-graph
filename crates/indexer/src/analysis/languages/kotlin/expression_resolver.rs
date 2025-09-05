use database::graph::RelationshipType;
use parser_core::kotlin::{
    ast::kotlin_fqn_to_string,
    types::{KotlinDefinitionInfo, KotlinDefinitionType, KotlinExpression, KotlinImportType},
};
use rustc_hash::FxHashMap;

use crate::{
    analysis::{
        languages::kotlin::{
            kotlin_file::{KotlinBinding, KotlinFile},
            types::{KotlinScopeTree, ScopeContext},
            utils::{full_import_path, get_binary_operator_function, get_unary_operator_function},
        },
        types::{
            DefinitionImportedSymbolRelationship, DefinitionNode, DefinitionRelationship,
            DefinitionType, ImportType, ImportedSymbolNode,
        },
    },
    parsing::processor::References,
};

#[derive(Default)]
pub(crate) struct Resolutions {
    definition_resolutions: Vec<DefinitionResolution>,
    import_resolutions: Vec<ImportResolution>,
}

#[derive(Debug, Clone)]
pub(crate) enum ResolvedType {
    Definition(DefinitionResolution),
    Import(ImportResolution),
}

#[derive(Debug, Clone)]
pub(crate) struct DefinitionResolution {
    pub name: String,
    pub fqn: String,
}

#[derive(Debug, Clone)]
pub(crate) struct ImportResolution {
    pub full_import_path: String,
}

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
                let range = (
                    reference.range.byte_offset.0 as u64,
                    reference.range.byte_offset.1 as u64,
                );
                let expression = reference.metadata.clone();

                let scope = reference.scope.clone();
                if scope.is_none() {
                    continue;
                }

                let from_definition = match self
                    .definition_nodes
                    .get(&kotlin_fqn_to_string(&scope.unwrap()))
                {
                    Some(definition) => definition,
                    None => continue,
                };

                if let Some(expression) = expression {
                    let mut resolutions = Resolutions::default();
                    self.resolve_expression(file_path, range, &expression, &mut resolutions);

                    for resolved_definition in resolutions.definition_resolutions {
                        let to_definition = self.definition_nodes.get(&resolved_definition.fqn);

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

                    for resolved_import in resolutions.import_resolutions {
                        if let Some(imported_symbol) =
                            self.import_nodes.get(&resolved_import.full_import_path)
                        {
                            definition_imported_symbol_relationships.push(
                                DefinitionImportedSymbolRelationship {
                                    file_path: file_path.to_string(),
                                    definition_fqn: from_definition.fqn.clone(),
                                    imported_symbol: imported_symbol.clone(),
                                    relationship_type: RelationshipType::Calls,
                                    definition_location: from_definition.location.clone(),
                                },
                            );
                        }
                    }
                }
            }
        }
    }

    pub fn resolve_expression(
        &self,
        file_path: &str,
        range: (u64, u64),
        expression: &KotlinExpression,
        resolutions: &mut Resolutions,
    ) -> Option<ResolvedType> {
        match expression {
            KotlinExpression::Identifier { name } => {
                self.resolve_identifier_expression(file_path, range, name, resolutions)
            }
            KotlinExpression::Call { name } => {
                self.resolve_call_expression(file_path, range, name, resolutions)
            }
            KotlinExpression::FieldAccess { target, member } => {
                let target = self.resolve_expression(file_path, range, target, resolutions);

                if let Some(ResolvedType::Definition(target)) = target {
                    return self.resolve_member_type_in_class(&target.fqn, member);
                } else if let Some(ResolvedType::Import(import)) = target {
                    resolutions.import_resolutions.push(import);
                }

                None
            }
            KotlinExpression::MemberFunctionCall { target, member } => {
                let target = self.resolve_expression(file_path, range, target, resolutions);

                if let Some(ResolvedType::Definition(target)) = target {
                    return self.resolve_function_type_in_class(&target.fqn, member, resolutions);
                } else if let Some(ResolvedType::Import(import)) = target {
                    resolutions.import_resolutions.push(import);
                }

                None
            }
            KotlinExpression::MethodReference { target, member } => {
                let target = match target {
                    Some(target) => self.resolve_expression(file_path, range, target, resolutions),
                    None => self.resolve_this_expression(file_path, range, None),
                };

                if let Some(ResolvedType::Definition(target)) = target {
                    return self.resolve_function_type_in_class(&target.fqn, member, resolutions);
                } else if let Some(ResolvedType::Import(import)) = target {
                    resolutions.import_resolutions.push(import);
                }

                None
            }
            KotlinExpression::Annotation { name } => {
                if let Some(resolution) = self.resolve_type_reference(name, file_path) {
                    match resolution {
                        ResolvedType::Definition(definition) => {
                            resolutions.definition_resolutions.push(definition.clone());
                            return Some(ResolvedType::Definition(definition));
                        }
                        ResolvedType::Import(import) => {
                            resolutions.import_resolutions.push(import);
                            return None;
                        }
                    }
                }

                None
            }
            KotlinExpression::Index { target } => {
                let target = self.resolve_expression(file_path, range, target, resolutions);

                if let Some(ResolvedType::Definition(target)) = target {
                    return self.resolve_function_type_in_class(&target.fqn, "get", resolutions);
                } else if let Some(ResolvedType::Import(import)) = target {
                    resolutions.import_resolutions.push(import);
                }

                None
            }
            KotlinExpression::This { label } => {
                self.resolve_this_expression(file_path, range, label.clone())
            }
            KotlinExpression::Super => self.resolve_super_expression(file_path, range),
            KotlinExpression::If { bodies: _ } => todo!(),
            KotlinExpression::Elvis { left: _, right: _ } => todo!(),
            KotlinExpression::When { entries: _ } => todo!(),
            KotlinExpression::Try {
                body: _,
                catch_clauses: _,
            } => todo!(),
            KotlinExpression::Lambda { expression } => {
                self.resolve_expression(file_path, range, expression, resolutions)
            }
            KotlinExpression::Parenthesized { expression } => {
                self.resolve_expression(file_path, range, expression, resolutions)
            }
            KotlinExpression::Unary { operator, target } => {
                let target = self.resolve_expression(file_path, range, target, resolutions);

                if let Some(ResolvedType::Definition(target)) = target
                    && let Some(member) = get_unary_operator_function(operator) {
                        return self.resolve_function_type_in_class(
                            &target.fqn,
                            &member,
                            resolutions,
                        );
                    }

                None
            }
            KotlinExpression::Binary {
                left,
                operator,
                right,
            } => {
                let left = self.resolve_expression(file_path, range, left, resolutions);
                self.resolve_expression(file_path, range, right, resolutions);

                if let Some(member) = get_binary_operator_function(operator)
                    && let Some(ResolvedType::Definition(target)) = left
                {
                    return self.resolve_function_type_in_class(&target.fqn, &member, resolutions);
                }

                None
            }
            KotlinExpression::Literal => None,
        }
    }

    fn resolve_this_expression(
        &self,
        file_path: &str,
        range: (u64, u64),
        label: Option<String>,
    ) -> Option<ResolvedType> {
        let file = self.files.get(file_path)?;
        let label = label.unwrap_or("".to_string());

        let mut current_scope = file.get_scope_at_offset(range.0);
        while let Some(scope) = current_scope {
            if let Some(function) = file.functions.get(&scope.fqn) {
                // We found an extension function but "this" refers to something else
                if label != function.name {
                    continue;
                }

                if let Some(receiver_type) = &function.receiver_type {
                    return self.resolve_type_reference(receiver_type, file_path);
                }
            } else if let Some(class) = file.classes.get(&scope.fqn) {
                if label != class.name {
                    continue;
                }

                return Some(ResolvedType::Definition(DefinitionResolution {
                    name: class.name.clone(),
                    fqn: class.fqn.clone(),
                }));
            }

            current_scope = file.get_parent_scope(scope);
        }

        None
    }

    fn resolve_super_expression(&self, file_path: &str, range: (u64, u64)) -> Option<ResolvedType> {
        let file = self.files.get(file_path)?;

        let mut current_scope = file.get_scope_at_offset(range.0);
        while let Some(scope) = current_scope {
            if let Some(class) = file.classes.get(&scope.fqn)
                && let Some(super_class) = &class.super_class
            {
                return self.resolve_type_reference(super_class, file_path);
            }

            current_scope = file.get_parent_scope(scope);
        }

        None
    }

    fn resolve_call_expression(
        &self,
        file_path: &str,
        range: (u64, u64),
        name: &str,
        resolutions: &mut Resolutions,
    ) -> Option<ResolvedType> {
        let file = self.files.get(file_path)?;

        let mut current_scope = file.get_scope_at_offset(range.0);
        while let Some(scope) = current_scope {
            let potential_fqn = format!("{}.{}", scope.fqn, name);
            if let Some(function) = file.functions.get(&potential_fqn) {
                resolutions
                    .definition_resolutions
                    .push(DefinitionResolution {
                        name: function.name.clone(),
                        fqn: potential_fqn,
                    });

                if let Some(return_type) = &function.return_type {
                    return self.resolve_type_reference(return_type, file_path);
                } else if let Some(init) = &function.init {
                    return self.resolve_expression(file_path, function.range, init, resolutions);
                }
            }

            let resolved_type_in_scope_context = match file.get_scope_context(scope) {
                ScopeContext::ExtensionFunction(receiver_type) => self
                    .resolve_function_type_in_super_type(
                        receiver_type.as_str(),
                        name,
                        file,
                        resolutions,
                    ),
                ScopeContext::Class => {
                    self.resolve_function_type_in_class_hierarchy(scope, name, file, resolutions)
                }
                _ => None,
            };

            if resolved_type_in_scope_context.is_some() {
                return resolved_type_in_scope_context;
            }

            current_scope = file.get_parent_scope(scope);
        }

        self.resolve_type_from_imports(file_path, name, resolutions)
    }

    fn resolve_function_type_in_class_hierarchy(
        &self,
        scope: &KotlinScopeTree,
        name: &str,
        file: &KotlinFile,
        resolutions: &mut Resolutions,
    ) -> Option<ResolvedType> {
        let class = file.classes.get(&scope.fqn)?;
        if let Some(companion_name) = &class.companion {
            let companion_fqn = format!("{}.{}", scope.fqn, companion_name);
            if file.classes.contains_key(&companion_fqn) {
                return self.resolve_function_type_in_class(&companion_fqn, name, resolutions);
            }

            if let Some(super_class) = &class.super_class {
                return self.resolve_function_type_in_super_type(
                    super_class,
                    name,
                    file,
                    resolutions,
                );
            }

            for interface in &class.super_interfaces {
                if let Some(resolved) =
                    self.resolve_function_type_in_super_type(interface, name, file, resolutions)
                {
                    return Some(resolved);
                }
            }
        }

        None
    }

    fn resolve_function_type_in_super_type(
        &self,
        super_type: &str,
        name: &str,
        file: &KotlinFile,
        resolutions: &mut Resolutions,
    ) -> Option<ResolvedType> {
        if let Some(resolved_type) = self.resolve_type_reference(super_type, &file.file_path)
            && let ResolvedType::Definition(definition) = resolved_type
        {
            return self.resolve_function_type_in_class(&definition.fqn, name, resolutions);
        }

        None
    }

    fn resolve_function_type_in_class(
        &self,
        class_fqn: &str,
        name: &str,
        resolutions: &mut Resolutions,
    ) -> Option<ResolvedType> {
        let file_path = self.definition_nodes.get(class_fqn)?.file_path().clone();
        let file = self.files.get(&file_path)?;
        let class = file.classes.get(class_fqn)?;

        let potential_function_fqn = format!("{}.{}", class_fqn, name);
        if let Some(function) = file.functions.get(&potential_function_fqn) {
            resolutions
                .definition_resolutions
                .push(DefinitionResolution {
                    name: function.name.clone(),
                    fqn: potential_function_fqn,
                });

            if let Some(return_type) = &function.return_type {
                return self.resolve_type_reference(return_type, &file_path);
            } else if let Some(init) = &function.init {
                return self.resolve_expression(
                    &file_path,
                    function.range,
                    init,
                    &mut Resolutions::default(),
                );
            }
        }

        if let Some(super_class) = &class.super_class {
            return self.resolve_function_type_in_super_type(super_class, name, file, resolutions);
        }

        for interface in &class.super_interfaces {
            if let Some(resolved) =
                self.resolve_function_type_in_super_type(interface, name, file, resolutions)
            {
                return Some(resolved);
            }
        }

        None
    }

    fn resolve_identifier_expression(
        &self,
        file_path: &str,
        range: (u64, u64),
        name: &str,
        resolutions: &mut Resolutions,
    ) -> Option<ResolvedType> {
        if let Some(resolved) =
            self.resolve_binding_type_from_scope_hierarchy(file_path, range, name)
        {
            return Some(resolved);
        }

        self.resolve_type_from_imports(file_path, name, resolutions)
    }

    fn resolve_binding_type_from_scope_hierarchy(
        &self,
        file_path: &str,
        range: (u64, u64),
        name: &str,
    ) -> Option<ResolvedType> {
        let file = self.files.get(file_path)?;

        let mut current_scope = file.get_scope_at_offset(range.0);
        while let Some(scope) = current_scope {
            // Check local bindings first
            if let Some(binding) = scope.definition_map.unique_definitions.get(name) {
                return self.resolve_binding_type(binding, file);
            }

            // Then check duplicated definitions with range matching
            if let Some(bindings) = scope.definition_map.duplicated_definitions.get(name) {
                for binding in bindings {
                    if binding.range.0 <= range.0 && binding.range.1 >= range.1 {
                        return self.resolve_binding_type(binding, file);
                    }
                }
            }

            // Lookup the type in the scope context
            let resolved_type_in_scope_context = match file.get_scope_context(scope) {
                ScopeContext::ExtensionFunction(receiver_type) => {
                    self.resolve_member_type_in_super_type(receiver_type.as_str(), name, file)
                }
                ScopeContext::Class => {
                    self.resolve_member_type_in_class_hierarchy(scope, name, file)
                }
                _ => None,
            };

            // Then check context-specific resolution
            if let Some(resolved) = resolved_type_in_scope_context {
                return Some(resolved);
            }

            // Move up scope hierarchy
            current_scope = file.get_parent_scope(scope);
        }

        None
    }

    fn resolve_member_type_in_class_hierarchy(
        &self,
        scope: &KotlinScopeTree,
        name: &str,
        file: &KotlinFile,
    ) -> Option<ResolvedType> {
        if let Some(class) = file.classes.get(&scope.fqn) {
            // Check the companion object first
            if let Some(companion_name) = &class.companion {
                let companion_fqn = format!("{}.{}", scope.fqn, companion_name);
                if let Some(companion) = file.classes.get(&companion_fqn) {
                    // Check containing class members
                    if let Some(resolved) = self.resolve_member_type_in_class(&companion_fqn, name)
                    {
                        return Some(resolved);
                    }

                    // Check containing class inheritance
                    if let Some(super_class) = &companion.super_class
                        && let Some(resolved) =
                            self.resolve_member_type_in_super_type(super_class, name, file)
                    {
                        return Some(resolved);
                    }

                    for interface in &companion.super_interfaces {
                        if let Some(resolved) =
                            self.resolve_member_type_in_super_type(interface, name, file)
                        {
                            return Some(resolved);
                        }
                    }
                }
            }

            // Check super class first
            if let Some(super_class) = &class.super_class
                && let Some(resolved) =
                    self.resolve_member_type_in_super_type(super_class, name, file)
            {
                return Some(resolved);
            }

            // Then check super interfaces
            for interface in &class.super_interfaces {
                if let Some(resolved) =
                    self.resolve_member_type_in_super_type(interface, name, file)
                {
                    return Some(resolved);
                }
            }
        }

        None
    }

    fn resolve_member_type_in_super_type(
        &self,
        super_type: &str,
        name: &str,
        file: &KotlinFile,
    ) -> Option<ResolvedType> {
        if let Some(resolved_type) = self.resolve_type_reference(super_type, &file.file_path)
            && let ResolvedType::Definition(definition) = resolved_type
        {
            return self.resolve_member_type_in_class(&definition.fqn, name);
        }

        None
    }

    fn resolve_member_type_in_class(&self, type_fqn: &str, name: &str) -> Option<ResolvedType> {
        // Find the file containing this type
        let target_file_path = self.definition_nodes.get(type_fqn)?.file_path().clone();
        let target_file = self.files.get(&target_file_path)?;

        // Look for the member in the type's scope
        if let Some(scope) = target_file.scopes.get(type_fqn) {
            // Check unique definitions
            if let Some(binding) = scope.definition_map.unique_definitions.get(name) {
                return self.resolve_binding_type(binding, target_file);
            }

            // Not there, let's check the super types
            if let Some(class) = target_file.classes.get(type_fqn) {
                if let Some(super_class) = &class.super_class
                    && let Some(resolved) =
                        self.resolve_member_type_in_super_type(super_class, name, target_file)
                {
                    return Some(resolved);
                }

                for interface in &class.super_interfaces {
                    if let Some(resolved) =
                        self.resolve_member_type_in_super_type(interface, name, target_file)
                    {
                        return Some(resolved);
                    }
                }
            }
        }

        None
    }

    fn resolve_type_reference(&self, type_name: &str, file_path: &str) -> Option<ResolvedType> {
        let file = self.files.get(file_path)?;

        // Check if it's a simple class name in the same package
        let potential_fqn = format!("{}.{}", file.package_name, type_name);
        if let Some(definition) = self.definition_nodes.get(&potential_fqn) {
            return Some(ResolvedType::Definition(DefinitionResolution {
                name: definition.name.clone(),
                fqn: definition.fqn.clone(),
            }));
        }

        // Check imported symbols
        if let Some(import_path) = file.imported_symbols.get(type_name)
            && let Some(definition) = self.definition_nodes.get(import_path)
        {
            return Some(ResolvedType::Definition(DefinitionResolution {
                name: definition.name.clone(),
                fqn: definition.fqn.clone(),
            }));
        }

        // Check wildcard imports
        for wildcard_import in &file.wildcard_imports {
            let full_import_path = format!("{}.{}", wildcard_import, type_name);
            if let Some(definition) = self.definition_nodes.get(&full_import_path) {
                return Some(ResolvedType::Definition(DefinitionResolution {
                    name: definition.name.clone(),
                    fqn: definition.fqn.clone(),
                }));
            }
        }

        None
    }

    pub fn resolve_binding_type(
        &self,
        binding: &KotlinBinding,
        file: &KotlinFile,
    ) -> Option<ResolvedType> {
        if let Some(binding_type) = &binding.binding_type {
            let type_fqn = format!("{}.{}", file.package_name, binding_type);
            if let Some(definition) = self.definition_nodes.get(&type_fqn) {
                return Some(ResolvedType::Definition(DefinitionResolution {
                    name: definition.name.clone(),
                    fqn: definition.fqn.clone(),
                }));
            } else if let Some(binding_type_import_path) = file.imported_symbols.get(binding_type) {
                if let Some(definition) = self.definition_nodes.get(binding_type_import_path) {
                    return Some(ResolvedType::Definition(DefinitionResolution {
                        name: definition.name.clone(),
                        fqn: definition.fqn.clone(),
                    }));
                }
            } else {
                for wildcard_import in file.wildcard_imports.iter() {
                    let full_import_path = format!("{}.{}", wildcard_import, binding_type);

                    if let Some(definition) = self.definition_nodes.get(&full_import_path) {
                        return Some(ResolvedType::Definition(DefinitionResolution {
                            name: definition.name.clone(),
                            fqn: definition.fqn.clone(),
                        }));
                    }
                }
            }
        } else if let Some(init) = &binding.init {
            return self.resolve_expression(
                &file.file_path,
                binding.range,
                init,
                &mut Resolutions::default(),
            );
        }

        None
    }

    fn resolve_type_from_imports(
        &self,
        file_path: &str,
        name: &str,
        resolutions: &mut Resolutions,
    ) -> Option<ResolvedType> {
        let file = self.files.get(file_path)?;

        // First look at the imported symbols
        if let Some(import_path) = file.imported_symbols.get(name) {
            if let Some(definition) = self.definition_nodes.get(import_path) {
                // If the definition is a property, resolve the type of the property.
                if matches!(
                    definition.definition_type,
                    DefinitionType::Kotlin(KotlinDefinitionType::Property)
                ) {
                    if let Some(binding) = file.constants.get(import_path) {
                        return self.resolve_binding_type(binding, file);
                    }
                } else if matches!(
                    definition.definition_type,
                    DefinitionType::Kotlin(KotlinDefinitionType::Function)
                ) {
                    if let Some(function) = file.functions.get(import_path) {
                        resolutions
                            .definition_resolutions
                            .push(DefinitionResolution {
                                name: function.name.clone(),
                                fqn: function.fqn.clone(),
                            });

                        if let Some(return_type) = &function.return_type {
                            return self.resolve_type_reference(return_type, file_path);
                        } else if let Some(init) = &function.init {
                            return self.resolve_expression(
                                file_path,
                                function.range,
                                init,
                                &mut Resolutions::default(),
                            );
                        }

                        return None;
                    }
                } else {
                    // Otherwise, resolve the definition directly.
                    return Some(ResolvedType::Definition(DefinitionResolution {
                        name: definition.name.clone(),
                        fqn: definition.fqn.clone(),
                    }));
                }
            } else if self.import_nodes.contains_key(import_path) {
                resolutions.import_resolutions.push(ImportResolution {
                    full_import_path: import_path.clone(),
                });

                return Some(ResolvedType::Import(ImportResolution {
                    full_import_path: import_path.clone(),
                }));
            }
        }

        // Then look at the wildcard imports
        for wildcard_import in file.wildcard_imports.iter() {
            let full_import_path = format!("{}.{}", wildcard_import, name);
            if let Some(definition) = self.definition_nodes.get(&full_import_path) {
                // If the definition is a property, resolve the type of the property.
                if matches!(
                    definition.definition_type,
                    DefinitionType::Kotlin(KotlinDefinitionType::Property)
                ) {
                    if let Some(binding) = file.constants.get(&full_import_path) {
                        return self.resolve_binding_type(binding, file);
                    }
                } else if matches!(
                    definition.definition_type,
                    DefinitionType::Kotlin(KotlinDefinitionType::Function)
                ) {
                    if let Some(function) = file.functions.get(&full_import_path) {
                        resolutions
                            .definition_resolutions
                            .push(DefinitionResolution {
                                name: function.name.clone(),
                                fqn: function.fqn.clone(),
                            });

                        if let Some(return_type) = &function.return_type {
                            return self.resolve_type_reference(return_type, file_path);
                        } else if let Some(init) = &function.init {
                            return self.resolve_expression(
                                file_path,
                                function.range,
                                init,
                                &mut Resolutions::default(),
                            );
                        }

                        return None;
                    }
                } else {
                    // Otherwise, resolve the definition directly.
                    return Some(ResolvedType::Definition(DefinitionResolution {
                        name: definition.name.clone(),
                        fqn: definition.fqn.clone(),
                    }));
                }
            }
        }

        None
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
