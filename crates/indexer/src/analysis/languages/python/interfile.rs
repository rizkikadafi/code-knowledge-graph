use std::{collections::{HashMap}, path::Path};

use crate::analysis::types::{DefinitionNode, FqnType, ImportedSymbolNode};

/// Given 'from foo.bar import symbol', returns possible files:
/// - foo/bar.py
/// - foo/bar/__init__.py
/// 
/// For relative imports like 'from .foo import symbol' from 'pkg/module.py':
/// - pkg/foo.py
/// - pkg/foo/__init__.py
/// 
/// Note that Python resolution order prioritizes packages over modules,
/// so the files returned are ordered by priority (highest first).
pub fn get_possible_symbol_locations(
    imported_symbol_node: &ImportedSymbolNode, 
    file_tree: &Vec<String>, 
    definition_map: &HashMap<(String, String), (DefinitionNode, FqnType)>
) -> Vec<String> {
    let mut possible_files = Vec::new();
    
    // Determine if it's a relative import
    let file_path = imported_symbol_node.location.file_path.clone().to_lowercase();
    let import_path = imported_symbol_node.import_path.clone().to_lowercase();
    let is_relative = import_path.starts_with('.');
    
    if is_relative {
        // Handle relative imports
        possible_files.extend(resolve_relative_import(&import_path, &file_path));
    } else {
        // Handle absolute imports
        possible_files.extend(resolve_absolute_import(
            &import_path,
            &file_path,
            file_tree,
        ));
    }

    // Filter to only files that exist in the tree
    possible_files
        .into_iter()
        .filter(|f| file_tree.contains(f))
        .collect()
}

/// Resolve relative imports like '.module', '..module', '...package.module', '.', '..', '...'
fn resolve_relative_import(
    module_path: &str,
    current_file: &str,
) -> Vec<String> {
    let mut possible_files = Vec::new();
    let current_path = Path::new(current_file);
    
    // Count leading dots
    let level = module_path.chars().take_while(|&c| c == '.').count();
    
    // Remove leading dots to get the actual module path
    let relative_module = if level < module_path.len() {
        &module_path[level..]
    } else {
        ""
    };
    
    // Navigate up the directory tree based on dot count
    let base_dir = if current_path.file_name() == Some(std::ffi::OsStr::new("__init__.py")) {
        // If we're in __init__.py, start from parent of parent
        let mut dir = current_path.to_path_buf();
        for _ in 0..=level {
            if let Some(parent) = dir.parent() {
                dir = parent.to_path_buf();
            }
        }
        dir
    } else {
        // If we're in a regular module, start from parent
        let mut dir = current_path.to_path_buf();
        for _ in 0..level {
            if let Some(parent) = dir.parent() {
                dir = parent.to_path_buf();
            }
        }
        dir
    };
    
    if !relative_module.is_empty() {
        // Convert module path to file paths
        let module_parts: Vec<&str> = relative_module.split('.').collect();
        possible_files.extend(get_possible_paths(&base_dir, &module_parts));
    } else {
        // Just dots (like 'from .. import something')
        // This imports from the __init__.py of the target package
        let init_file = base_dir.join("__init__.py");
        possible_files.push(init_file.to_string_lossy().to_string());
    }
    
    possible_files
}

fn resolve_absolute_import(
    module_path: &str,
    current_file: &str,
    file_tree: &Vec<String>,
) -> Vec<String> {
    let mut possible_files = Vec::new();
    possible_files
}

/// Get possible paths for a given module parts
/// - base_path: The base path to start from (e.g. /path/to/project)
/// - module_parts: The module parts to resolve (e.g. ['foo', 'bar'])
fn get_possible_paths(base_path: &Path, module_parts: &[&str]) -> Vec<String> {
    let mut possible_files = Vec::new();
    
    if module_parts.is_empty() {
        return possible_files;
    }
    
    // Build the path from parts
    let mut path = base_path.to_path_buf();
    for part in &module_parts[..module_parts.len() - 1] {
        path = path.join(part);
    }
    
    let last_part = module_parts[module_parts.len() - 1];
    
    // Option 1: It's a Python file
    let file_path = path.join(format!("{}.py", last_part));
    possible_files.push(file_path.to_string_lossy().to_string());
    
    // Option 2: It's a package with __init__.py
    let package_init = path.join(last_part).join("__init__.py");
    possible_files.push(package_init.to_string_lossy().to_string());
    
    // Option 3: For single module, could also be directly in base_path
    if module_parts.len() == 1 {
        let direct_file = base_path.join(format!("{}.py", last_part));
        let direct_file_str = direct_file.to_string_lossy().to_string();
        if !possible_files.contains(&direct_file_str) {
            possible_files.push(direct_file_str);
        }
    }
    
    possible_files
}