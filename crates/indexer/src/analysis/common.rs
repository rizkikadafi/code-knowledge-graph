//! Common utilities shared across language analyzers
//!
//! This module provides generic implementations of commonly duplicated functionality
//! to reduce code duplication and ensure consistency across language analyzers.

use crate::analysis::types::{
    DefinitionNode, ImportIdentifier,
    ImportedSymbolLocation,
};
use parser_core::utils::{HasRange, IntervalTree, Range};
use std::sync::Arc;

/// Generic function to create an ImportedSymbolLocation from any type with a range
///
/// This eliminates the need for each analyzer to implement this identically.
/// Used by: Python, Kotlin, Java, TypeScript, Rust, CSharp analyzers
///
/// # Example
/// ```ignore
/// let location = create_imported_symbol_location(&imported_symbol.range, "path/to/file.py");
/// ```
pub fn create_imported_symbol_location(range: Range, file_path: &str) -> ImportedSymbolLocation {
    ImportedSymbolLocation {
        file_path: file_path.to_string(),
        start_byte: range.byte_offset.0 as i64,
        end_byte: range.byte_offset.1 as i64,
        start_line: range.start.line as i32,
        end_line: range.end.line as i32,
        start_col: range.start.column as i32,
        end_col: range.end.column as i32,
    }
}

/// Generic function to create an ImportIdentifier from identifier info
///
/// This eliminates the need for each analyzer to implement this identically.
/// Used by: Python, Kotlin, Java, TypeScript, Rust, CSharp analyzers
///
/// Most language import types have: `identifier: Option<{ name: String, alias: Option<String> }>`
///
/// # Example
/// ```ignore
/// let identifier = create_imported_symbol_identifier(
///     imported_symbol.identifier.as_ref()
/// );
/// ```
pub fn create_imported_symbol_identifier(
    identifier: Option<&parser_core::imports::ImportIdentifier>,
) -> Option<ImportIdentifier> {
    identifier.map(|id| ImportIdentifier {
        name: id.name.clone(),
        alias: id.alias.clone(),
    })
}

// ============================================================================
// Interval Tree-based Definition Index
// ============================================================================
//
// ## Migration from HashMap to Interval Trees
//
// ### Problem with the Old Approach
//
// Previously, all analyzers used:
// ```rust
// HashMap<(String, String), (DefinitionNode, FqnType)>
// //      ^FQN   ^FilePath    ^Node         ^Type
// ```
//
// Finding parent definitions required:
// 1. Parsing the FQN string to extract parent components
// 2. Iterating through the HashMap to find matches
// 3. String comparisons and prefix matching
// **Complexity: O(n) where n = total definitions**
//
// ### Solution: Interval Trees
//
// Interval trees provide O(log n) lookups for range-based queries:
// - **Find parent**: Given a definition's byte range, find the smallest containing range
// - **Find children**: Given a definition's byte range, find all contained ranges
// - **Scope resolution**: Find the definition containing a reference's byte position
//
// ### Architecture
//
// 1. **`IndexedDefinition`**: A wrapper around DefinitionNode that implements `HasRange`
//    - Enables storage in interval trees
//    - Equality based on FQN + file path (unique identifier)
//
// 2. **`FileDefinitionIndex`**: Per-file interval tree + FQN map
//    - Interval tree for O(log n) range queries
//    - FQN HashMap for O(1) exact lookups
//    - All queries scoped to a single file
//
// 3. **`DefinitionIndex`**: Multi-file index
//    - Maps file_path -> FileDefinitionIndex
//    - Provides convenience methods for cross-file queries
//    - Can be built from old definition_map format for migration
//
// ### Migration Strategy
//
// **Phase 1: Dual Indexing** (Current - Ruby Analyzer)
// - Analyzers maintain BOTH old definition_map and new DefinitionIndex
// - `process_definitions`: Insert into both structures
// - `add_definition_relationships`: Use new index, ignore old map
// - **Status**: Ruby analyzer migrated ✓
//
// **Phase 2: Migrate All Analyzers**
// - Port Python, Java, Kotlin, TypeScript, CSharp, Rust analyzers
// - Each analyzer adds interval tree support
// - Keep definition_map parameter for compatibility
//
// **Phase 3: Remove definition_map**
// - Update mod.rs to stop passing definition_map
// - Remove definition_map parameters from all analyzer methods
// - Update add_nodes() to extract from DefinitionIndex
//
// ### Example Usage
//
// ```rust
// // Building the index
// let mut index = DefinitionIndex::new();
// index.add_definition(
//     "path/to/file.rs".to_string(),
//     definition_node,
//     fqn_type,
// );
//
// // Finding parent scope (O(log n))
// if let Some(parent) = index.find_parent("path/to/file.rs", child_range) {
//     println!("Parent: {}", parent.definition_node.fqn);
// }
//
// // Finding all children (O(log n + k))
// let children = index.find_children("path/to/file.rs", parent_range);
//
// // Finding definition at cursor position (O(log n))
// let def = index.find_containing_at_position("file.rs", byte_pos);
// ```
//
// ============================================================================

// Note: DefinitionNode now directly implements HasRange, PartialEq, and Eq
// in types.rs, so we can use it directly in the interval tree without a wrapper!

/// Newtype wrapper for Arc<DefinitionNode> to implement HasRange
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArcDefinitionNode(pub Arc<DefinitionNode>);

impl HasRange for ArcDefinitionNode {
    fn range(&self) -> Range {
        self.0.range()
    }
}

impl std::ops::Deref for ArcDefinitionNode {
    type Target = DefinitionNode;
    
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// Per-file definition index using interval trees for O(log n) scope lookups
///
/// This replaces the inefficient HashMap-based approach where we had to:
/// 1. Parse FQNs to extract parent components
/// 2. Iterate through all definitions to find matches
///
/// With interval trees, we can:
/// 1. Find the containing scope in O(log n) time
/// 2. Find all child definitions in O(log n + k) where k is the number of children
/// 3. Support byte-range-based lookups for reference resolution
///
/// **Key Point**: Uses `DefinitionNode` directly - no wrapper needed!
pub struct FileDefinitionIndex {
    /// File path this index covers
    pub file_path: String,
    /// Interval tree for efficient range-based lookups (keyed by byte ranges)
    pub interval_tree: IntervalTree<ArcDefinitionNode>,
}

impl FileDefinitionIndex {
    /// Create a new file definition index from definitions and optional FQN types
    pub fn new(
        file_path: String,
        definitions: Vec<ArcDefinitionNode>,
    ) -> Self {
        // Build interval tree for range-based lookups
        let intervals: Vec<(Range, ArcDefinitionNode)> = definitions
            .into_iter()
            .map(|def| (def.range(), def))
            .collect();

        let interval_tree = IntervalTree::new(intervals);

        Self {
            file_path,
            interval_tree
        }
    }

    /// Find the immediate parent definition containing the given range
    pub fn find_parent(&self, range: Range) -> Option<&ArcDefinitionNode> {
        self.interval_tree.find_immediate_parent(
            range.byte_offset.0 as u64,
            range.byte_offset.1 as u64,
        )
    }

    /// Find all definitions contained within the given range
    pub fn find_children(&self, range: Range) -> Vec<&ArcDefinitionNode> {
        self.interval_tree.find_immediate_children(
            range.byte_offset.0 as u64,
            range.byte_offset.1 as u64,
        )
    }

    /// Find the definition containing the given byte position
    pub fn find_containing_at_position(&self, byte_position: u64) -> Option<&ArcDefinitionNode> {
        self.interval_tree
            .find_immediate_parent(byte_position, byte_position)
    }
}
