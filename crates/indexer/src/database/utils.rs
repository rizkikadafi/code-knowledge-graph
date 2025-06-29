use std::collections::HashMap;

/// Relationship type mappings for efficient storage
#[derive(Debug, Clone)]
pub struct RelationshipTypeMapping {
    /// Map from relationship type string to integer ID
    type_to_id: HashMap<String, u8>,
    /// Map from integer ID to relationship type string
    id_to_type: HashMap<u8, String>,
    /// Next available ID
    next_id: u8,
}

impl Default for RelationshipTypeMapping {
    fn default() -> Self {
        Self::new()
    }
}

impl RelationshipTypeMapping {
    pub fn new() -> Self {
        let mut mapping = Self {
            type_to_id: HashMap::new(),
            id_to_type: HashMap::new(),
            next_id: 1, // Start from 1, reserve 0 for unknown/default
        };

        // Pre-register known relationship types
        mapping.register_known_types();
        mapping
    }

    fn register_known_types(&mut self) {
        let known_types = vec![
            // Directory relationships
            "DIR_CONTAINS_DIR",
            "DIR_CONTAINS_FILE",
            // File relationships
            "FILE_DEFINES",
            // Definition relationships - Module (only types handled by Ruby analysis)
            "MODULE_TO_CLASS",
            "MODULE_TO_MODULE",
            "MODULE_TO_METHOD",
            "MODULE_TO_SINGLETON_METHOD",
            "MODULE_TO_LAMBDA",
            "MODULE_TO_PROC",
            // Definition relationships - Class (only types handled by Ruby analysis)
            "CLASS_TO_METHOD",
            "CLASS_TO_SINGLETON_METHOD",
            "CLASS_TO_CLASS",
            "CLASS_TO_LAMBDA",
            "CLASS_TO_PROC",
        ];

        for rel_type in known_types {
            self.register_type(rel_type);
        }
    }

    pub fn register_type(&mut self, type_name: &str) -> u8 {
        if let Some(&id) = self.type_to_id.get(type_name) {
            return id;
        }

        let id = self.next_id;
        self.type_to_id.insert(type_name.to_string(), id);
        self.id_to_type.insert(id, type_name.to_string());
        self.next_id += 1;

        if self.next_id == 0 {
            panic!("Relationship type ID overflow! Consider using UINT16 instead of UINT8");
        }

        id
    }

    pub fn get_type_id(&self, type_name: &str) -> Option<u8> {
        self.type_to_id.get(type_name).copied()
    }

    pub fn get_type_name(&self, type_id: u8) -> Option<&String> {
        self.id_to_type.get(&type_id)
    }

    pub fn get_all_types(&self) -> Vec<&String> {
        self.id_to_type.values().collect()
    }
}

/// Node ID generator for assigning integer IDs to nodes
#[derive(Debug, Clone)]
pub struct NodeIdGenerator {
    /// Directory path to ID mapping
    directory_ids: HashMap<String, u32>,
    /// File path to ID mapping
    file_ids: HashMap<String, u32>,
    /// Definition FQN to ID mapping
    definition_ids: HashMap<String, u32>,
    /// Next available IDs for each type
    pub next_directory_id: u32,
    pub next_file_id: u32,
    pub next_definition_id: u32,
}

impl Default for NodeIdGenerator {
    fn default() -> Self {
        Self::new()
    }
}

impl NodeIdGenerator {
    pub fn new() -> Self {
        Self {
            directory_ids: HashMap::new(),
            file_ids: HashMap::new(),
            definition_ids: HashMap::new(),
            next_directory_id: 1,
            next_file_id: 1,
            next_definition_id: 1,
        }
    }

    pub fn get_or_assign_directory_id(&mut self, path: &str) -> u32 {
        if let Some(&id) = self.directory_ids.get(path) {
            return id;
        }

        let id = self.next_directory_id;
        self.directory_ids.insert(path.to_string(), id);
        self.next_directory_id += 1;
        id
    }

    pub fn get_or_assign_file_id(&mut self, path: &str) -> u32 {
        if let Some(&id) = self.file_ids.get(path) {
            return id;
        }

        let id = self.next_file_id;
        self.file_ids.insert(path.to_string(), id);
        self.next_file_id += 1;
        id
    }

    pub fn get_or_assign_definition_id(&mut self, fqn: &str) -> u32 {
        if let Some(&id) = self.definition_ids.get(fqn) {
            return id;
        }

        let id = self.next_definition_id;
        self.definition_ids.insert(fqn.to_string(), id);
        self.next_definition_id += 1;
        id
    }

    pub fn get_directory_id(&self, path: &str) -> Option<u32> {
        self.directory_ids.get(path).copied()
    }

    pub fn get_file_id(&self, path: &str) -> Option<u32> {
        self.file_ids.get(path).copied()
    }

    pub fn get_definition_id(&self, fqn: &str) -> Option<u32> {
        self.definition_ids.get(fqn).copied()
    }
}