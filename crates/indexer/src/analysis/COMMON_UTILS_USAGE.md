# Common Utilities Usage Guide

This guide shows how to refactor existing language analyzers to use the shared utilities in `common.rs`.

## Available Utilities

### 1. `create_imported_symbol_location(range, file_path)`
**Replaces:** Identical method in Python, Kotlin, Java, TypeScript, Rust, CSharp analyzers  
**Benefit:** Eliminates ~40 lines of duplicate code across 6 analyzers

### 2. `create_imported_symbol_identifier(identifier)`
**Replaces:** Identical method in Python, Kotlin, Java, TypeScript, Rust, CSharp analyzers  
**Benefit:** Eliminates ~40 lines of duplicate code across 6 analyzers

### 3. `get_parent_fqn_string(fqn, separator)`
**Replaces:** Nearly-identical method in Ruby, Python, Kotlin, Java, TypeScript, CSharp analyzers  
**Benefit:** Eliminates ~120 lines of near-duplicate code across 6 analyzers

### 4. `is_top_level_definition(fqn_len, has_package_prefix)`
**Replaces:** Small helper in Python, Kotlin, Java, CSharp analyzers  
**Benefit:** Provides consistent logic, eliminates ~20 lines

---

## Migration Examples

### Example 1: Python Analyzer - Import Location

**Before:**
```rust
fn create_imported_symbol_location(
    &self,
    imported_symbol: &PythonImportedSymbolInfo,
    file_path: &str,
) -> ImportedSymbolLocation {
    ImportedSymbolLocation {
        file_path: file_path.to_string(),
        start_byte: imported_symbol.range.byte_offset.0 as i64,
        end_byte: imported_symbol.range.byte_offset.1 as i64,
        start_line: imported_symbol.range.start.line as i32,
        end_line: imported_symbol.range.end.line as i32,
        start_col: imported_symbol.range.start.column as i32,
        end_col: imported_symbol.range.end.column as i32,
    }
}

// Usage:
let location = self.create_imported_symbol_location(imported_symbol, relative_file_path);
```

**After:**
```rust
use crate::analysis::common::create_imported_symbol_location;

// Method removed - use common utility directly

// Usage:
let location = create_imported_symbol_location(imported_symbol.range, relative_file_path);
```

**Impact:** 
- Lines removed: 14
- Lines added: 1 (import)
- Net reduction: 13 lines per analyzer × 6 analyzers = **78 lines saved**

---

### Example 2: Kotlin Analyzer - Import Identifier

**Before:**
```rust
fn create_imported_symbol_identifier(
    &self,
    imported_symbol: &KotlinImportedSymbolInfo,
) -> Option<ImportIdentifier> {
    if imported_symbol.identifier.is_some() {
        return Some(ImportIdentifier {
            name: imported_symbol.identifier.as_ref().unwrap().name.clone(),
            alias: imported_symbol.identifier.as_ref().unwrap().alias.clone(),
        });
    }
    None
}

// Usage:
let identifier = self.create_imported_symbol_identifier(imported_symbol);
```

**After:**
```rust
use crate::analysis::common::create_imported_symbol_identifier;

// Method removed - use common utility directly

// Usage:
let identifier = create_imported_symbol_identifier(imported_symbol.identifier.as_ref());
```

**Impact:** 
- Lines removed: 11
- Lines added: 1 (import)
- Net reduction: 10 lines per analyzer × 6 analyzers = **60 lines saved**

---

### Example 3: Java Analyzer - Parent FQN

**Before:**
```rust
fn get_parent_fqn_string(&self, fqn: &FqnType) -> Option<String> {
    match fqn {
        FqnType::Java(java_fqn) => {
            if java_fqn.len() <= 1 {
                return None;
            }

            let parent_parts: Vec<String> = java_fqn[..java_fqn.len() - 1]
                .iter()
                .map(|part| part.node_name.clone())
                .collect();

            if parent_parts.is_empty() {
                None
            } else {
                Some(parent_parts.join("."))
            }
        }
        _ => None,
    }
}

// Usage in add_definition_relationships:
if let Some(parent_fqn_string) = self.get_parent_fqn_string(child_fqn)
```

**After:**
```rust
use crate::analysis::common::{get_parent_fqn_string, FqnLike};
use crate::analysis::types::FqnType;

// Method removed - use common utility directly

// Usage in add_definition_relationships:
let parent_fqn_string = match child_fqn {
    FqnType::Java(java_fqn) => get_parent_fqn_string(java_fqn, "."),
    _ => None,
};

if let Some(parent_fqn_string) = parent_fqn_string
```

**Impact:** 
- Lines removed: 20
- Lines added: 5 (import + match expression)
- Net reduction: 15 lines per analyzer × 6 analyzers = **90 lines saved**

---

### Example 4: TypeScript Analyzer - Complete Refactor

**Before (process_imports):**
```rust
pub fn process_imports(
    &self,
    file_result: &FileProcessingResult,
    relative_file_path: &str,
    imported_symbol_map: &mut HashMap<(String, String), Vec<ImportedSymbolNode>>,
    relationships: &mut Vec<ConsolidatedRelationship>,
) {
    if let Some(imported_symbols) = &file_result.imported_symbols
        && let Some(imports) = imported_symbols.iter_typescript()
    {
        for imported_symbol in imports {
            let location = self.create_imported_symbol_location(imported_symbol, relative_file_path);
            let identifier = self.create_imported_symbol_identifier(imported_symbol);
            // ... rest of processing
        }
    }
}

fn create_imported_symbol_location(
    &self,
    imported_symbol: &TypeScriptImportedSymbolInfo,
    file_path: &str,
) -> ImportedSymbolLocation {
    // 11 lines of code
}

fn create_imported_symbol_identifier(
    &self,
    imported_symbol: &TypeScriptImportedSymbolInfo,
) -> Option<ImportIdentifier> {
    // 9 lines of code
}
```

**After:**
```rust
use crate::analysis::common::{
    create_imported_symbol_location,
    create_imported_symbol_identifier,
};

pub fn process_imports(
    &self,
    file_result: &FileProcessingResult,
    relative_file_path: &str,
    imported_symbol_map: &mut HashMap<(String, String), Vec<ImportedSymbolNode>>,
    relationships: &mut Vec<ConsolidatedRelationship>,
) {
    if let Some(imported_symbols) = &file_result.imported_symbols
        && let Some(imports) = imported_symbols.iter_typescript()
    {
        for imported_symbol in imports {
            let location = create_imported_symbol_location(imported_symbol.range, relative_file_path);
            let identifier = create_imported_symbol_identifier(imported_symbol.identifier.as_ref());
            // ... rest of processing
        }
    }
}

// Both helper methods removed!
```

**Impact:** 
- Lines removed: 22
- Lines added: 4 (imports)
- Net reduction: 18 lines per analyzer

---

## Full Integration Checklist

For each analyzer that uses these patterns:

### Phase 1: Import Location & Identifier (Quick Win)
- [ ] Add imports: `use crate::analysis::common::{create_imported_symbol_location, create_imported_symbol_identifier};`
- [ ] Update `process_imports()` to use common functions
- [ ] Remove private `create_imported_symbol_location()` method
- [ ] Remove private `create_imported_symbol_identifier()` method
- [ ] Run tests to verify no regressions

**Estimated time per analyzer:** 5-10 minutes  
**Analyzers to update:** Python, Kotlin, Java, TypeScript, Rust, CSharp (6 total)

### Phase 2: Parent FQN (Medium Effort)
- [ ] Add import: `use crate::analysis::common::{get_parent_fqn_string, FqnLike};`
- [ ] Update `add_definition_relationships()` to use common function with language-specific separator
- [ ] Remove private `get_parent_fqn_string()` method
- [ ] Run tests to verify no regressions

**Language-specific separators:**
- Ruby: `"::"` 
- Python: `"."`
- Kotlin: `"."`
- Java: `"."`
- TypeScript: `"::"`
- CSharp: `"."`

**Estimated time per analyzer:** 10-15 minutes  
**Analyzers to update:** Ruby, Python, Kotlin, Java, TypeScript, CSharp (6 total)

### Phase 3: Top-level Check (Optional, Small Win)
- [ ] Add import: `use crate::analysis::common::is_top_level_definition;`
- [ ] Replace inline checks or method with `is_top_level_definition(fqn.len(), HAS_PACKAGE)`
- [ ] Remove private `is_top_level_definition()` method if present
- [ ] Run tests

**Has package prefix:**
- Python: `false`
- Kotlin: `true`
- Java: `true`
- CSharp: `true`

**Estimated time per analyzer:** 5 minutes  
**Analyzers to update:** Python, Kotlin, Java, CSharp (4 total)

---

## Expected Overall Impact

### Code Reduction
- **Total lines removed:** ~200 lines
- **Total lines added:** ~30 lines (imports)
- **Net reduction:** ~170 lines of production code

### Benefits
1. **Consistency:** All analyzers use identical logic for common operations
2. **Maintainability:** Bug fixes in common code fix all analyzers
3. **Testing:** Common utilities tested once, benefit all languages
4. **Clarity:** Less code duplication makes intent clearer
5. **Future languages:** New analyzers can immediately use these utilities

### Risks (Low)
- Refactoring existing, tested code
- **Mitigation:** Existing test suite should catch any regressions
- **Recommendation:** Do one analyzer at a time, run full test suite after each

---

## Next Steps

1. **Start with one analyzer** (recommend TypeScript as it's simpler)
2. **Refactor in phases** (Phase 1 first, then 2, then 3)
3. **Run tests after each change**
4. **Verify no performance regression** (common code should be identical or faster)
5. **Once confident, migrate remaining analyzers**

## Example PR Structure

```
Phase 1: Migrate analyzers to common import utilities

- Refactored TypeScriptAnalyzer to use common::create_imported_symbol_location
- Refactored TypeScriptAnalyzer to use common::create_imported_symbol_identifier
- Removed duplicate helper methods
- All tests passing

Files changed: 2
Lines removed: 22
Lines added: 4
Net: -18 lines
```

