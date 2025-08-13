use super::{
    scope_resolver::ScopeResolver,
    type_map::{InferredType, ScopeId, VariableId},
};
use crate::analysis::types::{DefinitionNode, DefinitionRelationship, DefinitionCallRelationship, DefinitionLocation, DefinitionType};
use parser_core::ruby::types::RubyDefinitionType;
use crate::parsing::processor::{RubyReference, References};
use database::graph::RelationshipType;
use parser_core::ruby::{
    fqn::ruby_fqn_to_string,
    references::{
        expressions::{RubyExpressionSymbol, RubySymbolType},
        types::RubyReferenceType,
    },
};
use rayon::prelude::*;
use rustc_hash::FxHashMap;
use smallvec::SmallVec;
use std::sync::{Arc, Mutex};

/// Result of resolving a single expression symbol
#[derive(Debug, Clone)]
pub struct SymbolResolution {
    pub symbol: RubyExpressionSymbol,
    pub resolved_definition: Option<Arc<DefinitionNode>>,
    pub inferred_type: InferredType,
}

/// Context for expression resolution with memory optimizations
#[derive(Debug, Clone)]
pub struct ResolutionContext {
    pub current_scope: ScopeId,
    pub current_type: Option<String>,
    pub file_path: String,
}

/// High-performance Ruby expression resolver with parallel processing support
pub struct ExpressionResolver {
    scope_resolver: ScopeResolver,
    /// Cache for recently resolved symbols to avoid redundant work
    resolution_cache: FxHashMap<(String, String), Arc<DefinitionNode>>, // (symbol_name, context_type) -> definition
    /// Statistics for performance monitoring
    stats: ResolutionStats,
}

impl ExpressionResolver {
    /// Create a new expression resolver with estimated capacity
    pub fn new(estimated_definitions: usize, estimated_scopes: usize) -> Self {
        Self {
            scope_resolver: ScopeResolver::new(estimated_definitions, estimated_scopes),
            resolution_cache: FxHashMap::with_capacity_and_hasher(estimated_definitions / 5, Default::default()),
            stats: ResolutionStats::new(),
        }
    }
    
    /// Process all Ruby references with parallel processing for performance
    pub fn process_references(
        &mut self,
        references: &References,
        file_path: &str,
        definition_relationships: &mut Vec<DefinitionRelationship>,
        definition_call_relationships: &mut Vec<DefinitionCallRelationship>,
    ) {
        if let Some(ruby_refs) = references.iter_ruby() {
            let references_vec: Vec<_> = ruby_refs.collect();
            
            // Group references by scope for better cache locality
            let mut refs_by_scope: FxHashMap<String, Vec<&RubyReference>> = FxHashMap::default();
            
            for reference in &references_vec {
                if let Some(scope) = &reference.scope {
                    let scope_str = ruby_fqn_to_string(scope);
                    refs_by_scope.entry(scope_str).or_default().push(reference);
                }
            }
            
            // Process each scope's references sequentially to maintain type map consistency
            for (scope_str, scope_refs) in refs_by_scope {
                let scope_id = ScopeId::new(scope_str);
                self.process_scope_references(scope_refs, &scope_id, file_path, definition_relationships, definition_call_relationships);
            }
            
            self.stats.total_references_processed += references_vec.len();
        }
    }
    
    /// Process references within a single scope
    fn process_scope_references(
        &mut self,
        references: Vec<&RubyReference>,
        scope_id: &ScopeId,
        file_path: &str,
        definition_relationships: &mut Vec<DefinitionRelationship>,
        definition_call_relationships: &mut Vec<DefinitionCallRelationship>,
    ) {
        // Pre-allocate collections for this scope
        let mut batch_updates = Vec::with_capacity(references.len());
        let mut resolved_relationships = Vec::with_capacity(references.len() * 2); // Estimate 2 relationships per reference
        let mut resolved_call_relationships = Vec::with_capacity(references.len() * 2); // Estimate 2 call relationships per reference
        
        // Process assignments first to populate the type map
        for reference in references.iter().filter(|r| r.reference_type == RubyReferenceType::Assignment) {
            self.process_assignment_reference(
                reference,
                scope_id,
                file_path,
                &mut batch_updates,
                &mut resolved_relationships,
                &mut resolved_call_relationships,
            );
        }
        
        // Apply assignment updates to type map before processing calls
        if !batch_updates.is_empty() {
            self.scope_resolver.type_map_mut().batch_insert(batch_updates);
        }
        
        // Now process calls - they can now see the variable types from assignments
        for reference in references.iter().filter(|r| r.reference_type == RubyReferenceType::Call) {
            self.process_call_reference(
                reference,
                scope_id,
                file_path,
                &mut resolved_relationships,
                &mut resolved_call_relationships,
            );
        }
        
        // Handle other reference types
        for _reference in references.iter().filter(|r| !matches!(r.reference_type, RubyReferenceType::Assignment | RubyReferenceType::Call)) {
            self.stats.unhandled_references += 1;
        }
        
        // Add all resolved relationships
        definition_relationships.extend(resolved_relationships);
        definition_call_relationships.extend(resolved_call_relationships);
    }
    
    /// Process an assignment reference (e.g., `user = User.new`)
    fn process_assignment_reference(
        &mut self,
        reference: &RubyReference,
        scope_id: &ScopeId,
        file_path: &str,
        batch_updates: &mut Vec<(ScopeId, VariableId, InferredType)>,
        resolved_relationships: &mut Vec<DefinitionRelationship>,
        resolved_call_relationships: &mut Vec<DefinitionCallRelationship>,
    ) {
        if let Some(metadata) = &reference.metadata {
            if let Some(assignment_target) = &metadata.assignment_target {
                // Resolve the right-hand side of the assignment
                let mut context = ResolutionContext {
                    current_scope: scope_id.clone(),
                    current_type: None,
                    file_path: file_path.to_string(),
                };
                
                let final_type = self.resolve_symbol_chain(&metadata.symbols, &mut context, resolved_relationships, resolved_call_relationships);
                
                // Store the inferred type for the assigned variable
                let variable_id = VariableId::new(assignment_target.name.to_string());
                batch_updates.push((scope_id.clone(), variable_id, final_type));
                
                self.stats.assignments_processed += 1;
            }
        }
    }
    
    /// Process a call reference (e.g., `user.save`)
    fn process_call_reference(
        &mut self,
        reference: &RubyReference,
        scope_id: &ScopeId,
        file_path: &str,
        resolved_relationships: &mut Vec<DefinitionRelationship>,
        resolved_call_relationships: &mut Vec<DefinitionCallRelationship>,
    ) {
        if let Some(metadata) = &reference.metadata {
            let mut context = ResolutionContext {
                current_scope: scope_id.clone(),
                current_type: None,
                file_path: file_path.to_string(),
            };
            
            self.resolve_symbol_chain(&metadata.symbols, &mut context, resolved_relationships, resolved_call_relationships);
            self.stats.calls_processed += 1;
        }
    }
    
    /// Resolve a chain of symbols sequentially with type inference
    fn resolve_symbol_chain(
        &mut self,
        symbols: &SmallVec<[RubyExpressionSymbol; 4]>,
        context: &mut ResolutionContext,
        resolved_relationships: &mut Vec<DefinitionRelationship>,
        resolved_call_relationships: &mut Vec<DefinitionCallRelationship>,
    ) -> InferredType {
        let mut current_type = None;
        
        for (_i, symbol) in symbols.iter().enumerate() {
            let resolution = self.resolve_single_symbol(symbol, context, current_type.as_deref());
            
            // Method call resolution successfully working
            
            // Track method call resolution statistics
            if matches!(symbol.symbol_type, RubySymbolType::MethodCall | RubySymbolType::SafeMethodCall) {
                if resolution.resolved_definition.is_some() {
                    self.stats.successful_resolutions += 1;
                } else {
                    self.stats.failed_resolutions += 1;
                }
            }
            
            // Create both relationship and call relationship if we found a definition
            if let Some(ref definition) = resolution.resolved_definition {
                let call_location = DefinitionLocation {
                    file_path: context.file_path.clone(),
                    start_byte: symbol.range.byte_offset.0 as i64,
                    end_byte: symbol.range.byte_offset.1 as i64,
                    start_line: symbol.range.start.line as i32,
                    end_line: symbol.range.end.line as i32,
                    start_col: symbol.range.start.column as i32,
                    end_col: symbol.range.end.column as i32,
                };

                // Only create definition relationships if the calling scope is a valid method definition  
                // This prevents warnings about "Source definition ID not found"
                if let Some(calling_definition) = self.scope_resolver.definition_map().get_definition(context.current_scope.as_str()) {
                    // Additional validation: only create relationships for actual method definitions (instance and class methods)
                    if matches!(calling_definition.definition_type, DefinitionType::Ruby(RubyDefinitionType::Method | RubyDefinitionType::SingletonMethod)) {
                        let relationship = DefinitionRelationship {
                            from_file_path: context.file_path.clone(),
                            to_file_path: definition.location.file_path.clone(),
                            from_definition_fqn: context.current_scope.as_str().to_string(),
                            to_definition_fqn: definition.fqn.clone(),
                            from_location: calling_definition.location.clone(), // Use the calling method's definition location, not the call location
                            to_location: definition.location.clone(),
                            relationship_type: self.determine_relationship_type(&symbol.symbol_type),
                        };
                        resolved_relationships.push(relationship);
                    }
                }

                // Create call relationship - this is what tracks actual method calls
                let call_name = if let Some(ref receiver_type) = current_type {
                    format!("{}.{}", receiver_type, symbol.name)
                } else {
                    symbol.name.to_string()
                };

                // Only create call relationship if the calling method definition exists and is a real method
                // This prevents warnings about "Source definition ID not found"
                if let Some(calling_definition) = self.scope_resolver.definition_map().get_definition(context.current_scope.as_str()) {
                    // Additional validation: only create relationships for actual method definitions (instance and class methods)
                    // Skip if the scope represents a method call or other non-definition construct
                    if matches!(calling_definition.definition_type, DefinitionType::Ruby(RubyDefinitionType::Method | RubyDefinitionType::SingletonMethod)) {
                        let call_relationship = DefinitionCallRelationship {
                            from_file_path: context.file_path.clone(),
                            from_definition_fqn: context.current_scope.as_str().to_string(),
                            from_definition_location: calling_definition.location.clone(),
                            to_file_path: definition.location.file_path.clone(),
                            to_definition_fqn: definition.fqn.clone(),
                            to_definition_location: definition.location.clone(),
                            call_location,
                            call_name,
                            relationship_type: RelationshipType::Calls, // Use Calls for actual method calls
                        };
                        resolved_call_relationships.push(call_relationship);
                    }
                }
                // If calling method doesn't exist, we skip creating the call relationship
                // This is normal for calls from unrecognized scopes or framework code
                
                self.stats.successful_resolutions += 1;
            } else {
                self.stats.failed_resolutions += 1;
            }
            
            // Update type context for next symbol
            current_type = resolution.inferred_type.as_concrete().map(|s| s.to_string());
            
            // Cache the resolution for future use
            if let Some(ref definition) = resolution.resolved_definition {
                let cache_key = if let Some(ref context_type) = current_type {
                    (symbol.name.to_string(), context_type.clone())
                } else {
                    (symbol.name.to_string(), "global".to_string())
                };
                self.resolution_cache.insert(cache_key, definition.clone());
            }
        }
        
        current_type
            .map(InferredType::new_concrete)
            .unwrap_or(InferredType::Unknown)
    }
    
    /// Resolve a single symbol in the given context
    fn resolve_single_symbol(
        &mut self,
        symbol: &RubyExpressionSymbol,
        context: &ResolutionContext,
        receiver_type: Option<&str>,
    ) -> SymbolResolution {
        // Check cache first
        let cache_key = if let Some(receiver) = receiver_type {
            (symbol.name.to_string(), receiver.to_string())
        } else {
            (symbol.name.to_string(), "global".to_string())
        };
        
        if let Some(cached_definition) = self.resolution_cache.get(&cache_key) {
            let inferred_type = self.infer_symbol_type(symbol, receiver_type, Some(cached_definition));
            return SymbolResolution {
                symbol: symbol.clone(),
                resolved_definition: Some(cached_definition.clone()),
                inferred_type,
            };
        }
        
        // Resolve using scope resolver
        let resolved_definition = self.scope_resolver.resolve_symbol(
            &symbol.name,
            &symbol.symbol_type,
            &context.current_scope,
            receiver_type,
        ).cloned();
        
        let inferred_type = self.infer_symbol_type(symbol, receiver_type, resolved_definition.as_ref());
        
        SymbolResolution {
            symbol: symbol.clone(),
            resolved_definition,
            inferred_type,
        }
    }
    
    /// Infer the type of a symbol based on context and resolution
    fn infer_symbol_type(
        &self,
        symbol: &RubyExpressionSymbol,
        receiver_type: Option<&str>,
        resolved_definition: Option<&Arc<DefinitionNode>>,
    ) -> InferredType {
        match symbol.symbol_type {
            RubySymbolType::Constant => {
                // Constants typically refer to classes/modules
                InferredType::new_concrete(symbol.name.to_string())
            }
            RubySymbolType::MethodCall | RubySymbolType::SafeMethodCall => {
                if let Some(receiver) = receiver_type {
                    self.scope_resolver.infer_return_type(&symbol.name, receiver)
                } else {
                    InferredType::Unknown
                }
            }
            RubySymbolType::InstanceVariable => {
                // Instance variables: infer type from the variable name following ruby-lsp's approach
                if let Some(definition) = resolved_definition {
                    if matches!(definition.definition_type, DefinitionType::Ruby(RubyDefinitionType::Class)) {
                        let inferred_type = InferredType::new_concrete(definition.fqn.clone());

                        inferred_type
                    } else {
                        InferredType::Unknown
                    }
                } else {
                    InferredType::Unknown
                }
            }
            RubySymbolType::Identifier => {
                // Could be variable or method call - check if we resolved to a definition
                if let Some(definition) = resolved_definition {
                    // If we found a definition and it's a class, the identifier represents that type
                    if matches!(definition.definition_type, DefinitionType::Ruby(RubyDefinitionType::Class)) {
                        let inferred_type = InferredType::new_concrete(definition.fqn.clone());

                        inferred_type
                    } else if let Some(receiver) = receiver_type {
                        // It's a method call
                        self.scope_resolver.infer_return_type(&symbol.name, receiver)
                    } else {
                        InferredType::Unknown
                    }
                } else {
                    // No definition found - likely a variable
                    InferredType::Unknown
                }
            }
            _ => InferredType::Unknown,
        }
    }
    
    /// Determine the appropriate relationship type for a symbol
    fn determine_relationship_type(&self, symbol_type: &RubySymbolType) -> RelationshipType {
        match symbol_type {
            RubySymbolType::MethodCall | RubySymbolType::SafeMethodCall => RelationshipType::MethodToMethod,
            RubySymbolType::Constant => RelationshipType::ClassToClass,
            RubySymbolType::Identifier => RelationshipType::MethodToMethod, // Most likely scenario
            _ => RelationshipType::MethodToMethod, // Default fallback
        }
    }
    
    /// Add definitions to the resolver (delegated to scope resolver)
    pub fn add_definition(&mut self, fqn: String, node: DefinitionNode, fqn_type: &crate::analysis::types::FqnType) {
        self.scope_resolver.add_definition(fqn, node, fqn_type);
    }
    
    /// Clear caches to free memory
    pub fn clear_caches(&mut self) {
        self.resolution_cache.clear();
        self.scope_resolver.clear();
        
        // Shrink if over-allocated
        if self.resolution_cache.capacity() > 1000 {
            self.resolution_cache.shrink_to_fit();
        }
    }
    
    /// Get performance statistics
    pub fn get_stats(&self) -> &ResolutionStats {
        &self.stats
    }
    
    /// Reset statistics
    pub fn reset_stats(&mut self) {
        self.stats = ResolutionStats::new();
    }
    
    /// Get memory usage estimate
    pub fn estimate_memory_usage(&self) -> usize {
        let cache_size = self.resolution_cache.len() * 
            std::mem::size_of::<((String, String), Arc<DefinitionNode>)>();
        let stats_size = std::mem::size_of::<ResolutionStats>();
        
        cache_size + stats_size
    }
}

/// Performance and accuracy statistics
#[derive(Debug, Clone)]
pub struct ResolutionStats {
    pub total_references_processed: usize,
    pub assignments_processed: usize,
    pub calls_processed: usize,
    pub successful_resolutions: usize,
    pub failed_resolutions: usize,
    pub cache_hits: usize,
    pub cache_misses: usize,
    pub unhandled_references: usize,
}

impl ResolutionStats {
    pub fn new() -> Self {
        Self {
            total_references_processed: 0,
            assignments_processed: 0,
            calls_processed: 0,
            successful_resolutions: 0,
            failed_resolutions: 0,
            cache_hits: 0,
            cache_misses: 0,
            unhandled_references: 0,
        }
    }
    
    pub fn success_rate(&self) -> f64 {
        if self.successful_resolutions + self.failed_resolutions == 0 {
            0.0
        } else {
            self.successful_resolutions as f64 / 
            (self.successful_resolutions + self.failed_resolutions) as f64
        }
    }
    
    pub fn cache_hit_rate(&self) -> f64 {
        if self.cache_hits + self.cache_misses == 0 {
            0.0
        } else {
            self.cache_hits as f64 / (self.cache_hits + self.cache_misses) as f64
        }
    }
}

/// Parallel batch processing for large codebases
pub struct BatchExpressionProcessor {
    resolvers: Vec<Mutex<ExpressionResolver>>,
    chunk_size: usize,
}

impl BatchExpressionProcessor {
    pub fn new(num_threads: usize, estimated_definitions: usize, estimated_scopes: usize) -> Self {
        let mut resolvers = Vec::with_capacity(num_threads);
        for _ in 0..num_threads {
            resolvers.push(Mutex::new(ExpressionResolver::new(
                estimated_definitions / num_threads,
                estimated_scopes / num_threads,
            )));
        }
        
        Self {
            resolvers,
            chunk_size: 100, // Process references in chunks of 100
        }
    }
    
    /// Process multiple files' references in parallel
    pub fn process_files_parallel(
        &self,
        files_references: Vec<(&References, &str)>,
    ) -> Vec<Vec<DefinitionRelationship>> {
        files_references
            .par_chunks(self.chunk_size)
            .enumerate()
            .map(|(chunk_idx, chunk)| {
                let resolver_idx = chunk_idx % self.resolvers.len();
                let mut resolver = self.resolvers[resolver_idx].lock().unwrap();
                
                let mut all_relationships = Vec::new();
                for (references, file_path) in chunk {
                    let mut file_relationships = Vec::new();
                    let mut file_call_relationships = Vec::new();
                    resolver.process_references(references, file_path, &mut file_relationships, &mut file_call_relationships);
                    all_relationships.extend(file_relationships);
                    // TODO: Return call relationships as well
                }
                
                all_relationships
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::types::{DefinitionType, DefinitionLocation};
    use parser_core::ruby::types::{RubyDefinitionType, RubyFqn};
    use parser_core::utils::Range;

    #[test]
    fn test_expression_resolver_basic() {
        let mut resolver = ExpressionResolver::new(100, 50);
        
        // Add a test definition
        let node = DefinitionNode::new(
            "User#save".to_string(),
            "save".to_string(),
            DefinitionType::Ruby(RubyDefinitionType::Method),
            DefinitionLocation {
                file_path: "user.rb".to_string(),
                start_byte: 0,
                end_byte: 10,
                start_line: 1,
                end_line: 1,
                start_col: 0,
                end_col: 10,
            },
        );
        
        let ruby_fqn = RubyFqn {
            parts: std::sync::Arc::new(smallvec::SmallVec::from_vec(vec![
                parser_core::ruby::types::RubyFqnPart {
                    node_name: "User".to_string(),
                    node_type: parser_core::ruby::types::RubyFqnPartType::Class,
                    metadata: Default::default(),
                    range: Range::new(
                        parser_core::utils::Position { line: 1, column: 0 },
                        parser_core::utils::Position { line: 1, column: 4 },
                        (0, 4),
                    ),
                },
                parser_core::ruby::types::RubyFqnPart {
                    node_name: "save".to_string(),
                    node_type: parser_core::ruby::types::RubyFqnPartType::Method,
                    metadata: Default::default(),
                    range: Range::new(
                        parser_core::utils::Position { line: 2, column: 0 },
                        parser_core::utils::Position { line: 2, column: 4 },
                        (20, 24),
                    ),
                },
            ])),
        };
        
        resolver.add_definition("User#save".to_string(), node, &crate::analysis::types::FqnType::Ruby(ruby_fqn));
        
        // Test resolution
        let scope = ScopeId::new("TestClass#test_method".to_string());
        let symbol = RubyExpressionSymbol {
            symbol_type: RubySymbolType::MethodCall,
            name: "save".into(),
            range: Range::new(
                parser_core::utils::Position { line: 1, column: 0 },
                parser_core::utils::Position { line: 1, column: 4 },
                (0, 4),
            ),
        };
        
        let context = ResolutionContext {
            current_scope: scope.clone(),
            current_type: Some("User".to_string()),
            file_path: "test.rb".to_string(),
        };
        
        let resolution = resolver.resolve_single_symbol(&symbol, &context, Some("User"));
        assert!(resolution.resolved_definition.is_some());
    }
    
    #[test]
    fn test_resolution_stats() {
        let mut stats = ResolutionStats::new();
        stats.successful_resolutions = 80;
        stats.failed_resolutions = 20;
        
        assert_eq!(stats.success_rate(), 0.8);
    }
}
