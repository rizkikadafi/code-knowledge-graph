//! Common utilities shared across language analyzers
//!
//! This module provides generic implementations of commonly duplicated functionality
//! to reduce code duplication and ensure consistency across language analyzers.

use crate::analysis::types::{ImportIdentifier, ImportedSymbolLocation};
use parser_core::utils::Range;

/// Trait for FQN types to support parent extraction
pub trait FqnLike {
    /// Get the number of parts in the FQN
    fn len(&self) -> usize;
    
    /// Check if the FQN is empty
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    
    /// Get parts of the FQN as strings
    fn parts_as_strings(&self) -> Vec<String>;
}

/// Generic function to create an ImportedSymbolLocation from any type with a range
///
/// This eliminates the need for each analyzer to implement this identically.
/// Used by: Python, Kotlin, Java, TypeScript, Rust, CSharp analyzers
///
/// # Example
/// ```ignore
/// let location = create_imported_symbol_location(&imported_symbol.range, "path/to/file.py");
/// ```
pub fn create_imported_symbol_location(
    range: Range,
    file_path: &str,
) -> ImportedSymbolLocation {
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

/// Generic function to get parent FQN string from any FQN-like type
///
/// This eliminates near-duplicate implementations across analyzers.
/// Used by: Ruby, Python, Kotlin, Java, TypeScript, CSharp analyzers
///
/// # Arguments
/// * `fqn` - The FQN to get the parent from
/// * `separator` - The separator to join parts with ("::" for Ruby/TypeScript, "." for others)
///
/// # Example
/// ```ignore
/// // For Ruby with "::" separator
/// let parent = get_parent_fqn_string(&ruby_fqn, "::");
///
/// // For Python with "." separator  
/// let parent = get_parent_fqn_string(&python_fqn, ".");
/// ```
pub fn get_parent_fqn_string<F: FqnLike>(fqn: &F, separator: &str) -> Option<String> {
    if fqn.len() <= 1 {
        return None;
    }

    let parts = fqn.parts_as_strings();
    let parent_parts: Vec<String> = parts[..parts.len() - 1].to_vec();

    if parent_parts.is_empty() {
        None
    } else {
        Some(parent_parts.join(separator))
    }
}

/// Helper to check if a definition is top-level based on FQN length
///
/// Common pattern across analyzers with slight variations for packages/namespaces.
/// Used by: Python, Kotlin, Java, CSharp analyzers
///
/// # Arguments
/// * `fqn_len` - Length of the FQN
/// * `has_package_prefix` - Whether the FQN might have a package/namespace prefix
pub fn is_top_level_definition(fqn_len: usize, has_package_prefix: bool) -> bool {
    if has_package_prefix {
        // For languages with package/namespace (Java, Kotlin, CSharp)
        fqn_len == 1 || fqn_len == 2
    } else {
        // For languages without package prefix (Python)
        fqn_len == 1
    }
}

// ============================================================================
// FqnLike implementations for language FQN types
// ============================================================================

impl FqnLike for parser_core::python::types::PythonFqn {
    fn len(&self) -> usize {
        self.parts.len()
    }

    fn parts_as_strings(&self) -> Vec<String> {
        self.parts
            .iter()
            .map(|part| part.node_name.replace('.', "#"))
            .collect()
    }
}

impl FqnLike for parser_core::kotlin::types::KotlinFqn {
    fn len(&self) -> usize {
        // Kotlin FQN is a Vec-like type, use its len via deref
        <[_]>::len(self)
    }

    fn parts_as_strings(&self) -> Vec<String> {
        self.iter().map(|part| part.node_name.clone()).collect()
    }
}

impl FqnLike for parser_core::java::types::JavaFqn {
    fn len(&self) -> usize {
        // Java FQN is a Vec-like type, use its len via deref
        <[_]>::len(self)
    }

    fn parts_as_strings(&self) -> Vec<String> {
        self.iter().map(|part| part.node_name.clone()).collect()
    }
}

impl FqnLike for parser_core::typescript::types::TypeScriptFqn {
    fn len(&self) -> usize {
        // TypeScript FQN is a Vec-like type, use its len via deref
        <[_]>::len(self)
    }

    fn parts_as_strings(&self) -> Vec<String> {
        self.iter()
            .map(|part| part.node_name.as_str().to_string())
            .collect()
    }
}

impl FqnLike for parser_core::csharp::types::CSharpFqn {
    fn len(&self) -> usize {
        // CSharp FQN is a Vec-like type, use its len via deref
        <[_]>::len(self)
    }

    fn parts_as_strings(&self) -> Vec<String> {
        self.iter().map(|part| part.node_name.clone()).collect()
    }
}

impl FqnLike for parser_core::ruby::types::RubyFqn {
    fn len(&self) -> usize {
        self.parts.len()
    }

    fn parts_as_strings(&self) -> Vec<String> {
        self.parts
            .iter()
            .map(|part| part.node_name.to_string())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_top_level_definition() {
        // Python style (no package prefix)
        assert!(is_top_level_definition(1, false));
        assert!(!is_top_level_definition(2, false));

        // Java/Kotlin/CSharp style (with package prefix)
        assert!(is_top_level_definition(1, true));
        assert!(is_top_level_definition(2, true));
        assert!(!is_top_level_definition(3, true));
    }
}

