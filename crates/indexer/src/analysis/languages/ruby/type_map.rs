use rustc_hash::FxHashMap;
use smallvec::SmallVec;
use std::sync::Arc;

/// Compact scope identifier using string interning for memory efficiency
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ScopeId(Arc<str>);

impl ScopeId {
    pub fn new(scope_fqn: String) -> Self {
        Self(scope_fqn.into())
    }
    
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Efficient variable identifier using string interning
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct VariableId(Arc<str>);

impl VariableId {
    pub fn new(variable_name: String) -> Self {
        Self(variable_name.into())
    }
    
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Type information for a variable, optimized for Ruby's dynamic nature
#[derive(Debug, Clone)]
pub enum InferredType {
    /// Known concrete type (class name)
    Concrete(Arc<str>),
    /// Multiple possible types (for control flow branches)
    Union(SmallVec<[Arc<str>; 2]>),
    /// Unknown type
    Unknown,
    /// Self reference within a class/module
    SelfType(Arc<str>),
}

impl InferredType {
    pub fn new_concrete(type_name: String) -> Self {
        Self::Concrete(type_name.into())
    }
    
    pub fn new_self_type(class_name: String) -> Self {
        Self::SelfType(class_name.into())
    }
    
    pub fn as_concrete(&self) -> Option<&str> {
        match self {
            Self::Concrete(type_name) => Some(type_name),
            Self::SelfType(class_name) => Some(class_name),
            _ => None,
        }
    }
    
    pub fn merge(self, other: InferredType) -> InferredType {
        match (self, other) {
            (Self::Concrete(a), Self::Concrete(b)) if a == b => Self::Concrete(a),
            (Self::Concrete(a), Self::Concrete(b)) => {
                let mut union = SmallVec::new();
                union.push(a);
                union.push(b);
                Self::Union(union)
            }
            (Self::Union(mut union), Self::Concrete(type_name)) => {
                if !union.contains(&type_name) {
                    union.push(type_name);
                }
                Self::Union(union)
            }
            (Self::Concrete(type_name), Self::Union(mut union)) => {
                if !union.contains(&type_name) {
                    union.insert(0, type_name);
                }
                Self::Union(union)
            }
            (Self::Union(mut a), Self::Union(b)) => {
                for type_name in b {
                    if !a.contains(&type_name) {
                        a.push(type_name);
                    }
                }
                Self::Union(a)
            }
            (_, Self::Unknown) | (Self::Unknown, _) => Self::Unknown,
            (a, _) => a, // Prefer first type in ambiguous cases
        }
    }
}

/// High-performance type tracking map with memory optimizations
pub struct TypeMap {
    /// Main storage: (scope, variable) -> type
    /// Uses FxHashMap for better performance than stdlib HashMap
    types: FxHashMap<(ScopeId, VariableId), InferredType>,
    
    /// Scope hierarchy for efficient lookup traversal
    /// Maps child scope to parent scope
    scope_hierarchy: FxHashMap<ScopeId, ScopeId>,
    
    /// Pre-allocated capacity hints to reduce allocations
    estimated_capacity: usize,
}

impl TypeMap {
    /// Create a new TypeMap with estimated capacity for memory efficiency
    pub fn new(estimated_scopes: usize) -> Self {
        // Estimate: average 4 variables per scope
        let estimated_capacity = estimated_scopes * 4;
        
        Self {
            types: FxHashMap::with_capacity_and_hasher(estimated_capacity, Default::default()),
            scope_hierarchy: FxHashMap::with_capacity_and_hasher(estimated_scopes, Default::default()),
            estimated_capacity,
        }
    }
    
    /// Insert or update a variable's type in a specific scope
    pub fn insert(&mut self, scope: ScopeId, variable: VariableId, inferred_type: InferredType) {
        let key = (scope, variable);
        
        match self.types.get_mut(&key) {
            Some(existing_type) => {
                // Merge with existing type for better accuracy in control flow
                *existing_type = std::mem::replace(existing_type, InferredType::Unknown)
                    .merge(inferred_type);
            }
            None => {
                self.types.insert(key, inferred_type);
            }
        }
    }
    
    /// Look up a variable's type following Ruby's scope resolution rules
    pub fn lookup(&self, scope: &ScopeId, variable: &VariableId) -> Option<&InferredType> {
        // Start with current scope
        let mut current_scope = Some(scope);
        
        while let Some(scope_id) = current_scope {
            if let Some(inferred_type) = self.types.get(&(scope_id.clone(), variable.clone())) {
                return Some(inferred_type);
            }
            
            // Move to parent scope
            current_scope = self.scope_hierarchy.get(scope_id);
        }
        
        None
    }
    
    /// Register a scope hierarchy relationship
    pub fn register_scope_hierarchy(&mut self, child_scope: ScopeId, parent_scope: ScopeId) {
        self.scope_hierarchy.insert(child_scope, parent_scope);
    }
    
    /// Clear all stored data to free memory
    pub fn clear(&mut self) {
        self.types.clear();
        self.scope_hierarchy.clear();
        
        // Shrink if we over-allocated significantly
        if self.types.capacity() > self.estimated_capacity * 2 {
            self.types.shrink_to_fit();
            self.scope_hierarchy.shrink_to_fit();
        }
    }
    
    /// Get current memory usage statistics
    pub fn memory_stats(&self) -> TypeMapMemoryStats {
        TypeMapMemoryStats {
            types_count: self.types.len(),
            types_capacity: self.types.capacity(),
            scope_hierarchy_count: self.scope_hierarchy.len(),
            scope_hierarchy_capacity: self.scope_hierarchy.capacity(),
            estimated_memory_bytes: self.estimate_memory_usage(),
        }
    }
    
    /// Estimate memory usage in bytes
    fn estimate_memory_usage(&self) -> usize {
        // Rough estimate: each entry in types map + scope hierarchy
        let types_size = self.types.capacity() * (
            std::mem::size_of::<(ScopeId, VariableId)>() + 
            std::mem::size_of::<InferredType>()
        );
        let hierarchy_size = self.scope_hierarchy.capacity() * (
            std::mem::size_of::<ScopeId>() * 2
        );
        
        types_size + hierarchy_size
    }
    
    /// Get all variables in a specific scope (for debugging/analysis)
    pub fn get_scope_variables(&self, scope: &ScopeId) -> Vec<(&VariableId, &InferredType)> {
        self.types
            .iter()
            .filter_map(|((s, v), t)| if s == scope { Some((v, t)) } else { None })
            .collect()
    }
    
    /// Parallel batch update for processing multiple assignments efficiently
    pub fn batch_insert(&mut self, updates: Vec<(ScopeId, VariableId, InferredType)>) {
        // Reserve additional capacity if needed
        let additional_capacity = updates.len();
        if self.types.len() + additional_capacity > self.types.capacity() {
            self.types.reserve(additional_capacity);
        }
        
        for (scope, variable, inferred_type) in updates {
            self.insert(scope, variable, inferred_type);
        }
    }
}

/// Memory usage statistics for monitoring performance
#[derive(Debug, Clone)]
pub struct TypeMapMemoryStats {
    pub types_count: usize,
    pub types_capacity: usize,
    pub scope_hierarchy_count: usize,
    pub scope_hierarchy_capacity: usize,
    pub estimated_memory_bytes: usize,
}

impl TypeMapMemoryStats {
    pub fn memory_usage_mb(&self) -> f64 {
        self.estimated_memory_bytes as f64 / (1024.0 * 1024.0)
    }
    
    pub fn utilization_percentage(&self) -> f64 {
        if self.types_capacity == 0 {
            0.0
        } else {
            (self.types_count as f64 / self.types_capacity as f64) * 100.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_type_map_basic_operations() {
        let mut type_map = TypeMap::new(10);
        
        let scope = ScopeId::new("MyClass#my_method".to_string());
        let variable = VariableId::new("user".to_string());
        let inferred_type = InferredType::new_concrete("User".to_string());
        
        type_map.insert(scope.clone(), variable.clone(), inferred_type);
        
        let result = type_map.lookup(&scope, &variable);
        assert!(result.is_some());
        assert_eq!(result.unwrap().as_concrete(), Some("User"));
    }
    
    #[test]
    fn test_scope_hierarchy_lookup() {
        let mut type_map = TypeMap::new(10);
        
        let parent_scope = ScopeId::new("MyClass".to_string());
        let child_scope = ScopeId::new("MyClass#my_method".to_string());
        let variable = VariableId::new("class_var".to_string());
        
        // Register hierarchy
        type_map.register_scope_hierarchy(child_scope.clone(), parent_scope.clone());
        
        // Insert variable in parent scope
        type_map.insert(parent_scope, variable.clone(), InferredType::new_concrete("String".to_string()));
        
        // Should find variable when looking from child scope
        let result = type_map.lookup(&child_scope, &variable);
        assert!(result.is_some());
        assert_eq!(result.unwrap().as_concrete(), Some("String"));
    }
    
    #[test]
    fn test_type_merging() {
        let type1 = InferredType::new_concrete("User".to_string());
        let type2 = InferredType::new_concrete("Admin".to_string());
        
        let merged = type1.merge(type2);
        
        match merged {
            InferredType::Union(types) => {
                assert_eq!(types.len(), 2);
                assert!(types.iter().any(|t| t.as_ref() == "User"));
                assert!(types.iter().any(|t| t.as_ref() == "Admin"));
            }
            _ => panic!("Expected Union type"),
        }
    }
}
