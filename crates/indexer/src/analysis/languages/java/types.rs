use std::collections::HashMap;


use crate::analysis::languages::java::java_file::JavaBinding;

pub(crate) struct DefinitionMap {
    // FQN -> Definition
    pub unique_definitions: HashMap<String, Box<JavaBinding>>,
    // FQN -> Duplicated Definitions
    pub duplicated_definitions: HashMap<String, Vec<Box<JavaBinding>>>,
}

impl DefinitionMap {
    pub fn new() -> Self {
        Self {
            unique_definitions: HashMap::new(),
            duplicated_definitions: HashMap::new(),
        }
    }
}

pub(crate) struct ScopeTree {
    pub name: String,
    pub fqn: String,
    pub range: (u64, u64),
    pub definition_map: DefinitionMap,
}

impl ScopeTree {
    pub fn new(name: String, fqn: String, range: (u64, u64)) -> Self {
        Self {
            name,
            fqn,
            range,
            definition_map: DefinitionMap::new(),
        }
    }

    pub fn add_binding(&mut self, name: String, binding: Box<JavaBinding>) {
        if self.definition_map.unique_definitions.contains_key(&name) {
            self.definition_map.unique_definitions.remove(&name);
            self.definition_map
                .duplicated_definitions
                .entry(name)
                .or_default()
                .push(binding);
        } else {
            self.definition_map.unique_definitions.insert(name, binding);
        }
    }
}
