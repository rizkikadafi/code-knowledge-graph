# Language Analyzer Method Comparison

This document compares the methods across all language analyzers to identify patterns for potential generalization.

## Method Presence Matrix

| Method | Ruby | Python | Kotlin | Java | TypeScript | Rust | CSharp |
|--------|------|--------|--------|------|------------|------|--------|
| `new()` | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| `process_definitions()` | ✅ (Result) | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| `process_imports()` | ❌ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| `add_definition_relationships()` | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| `process_references()` | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ |
| `get_parent_fqn_string()` | ✅* | ✅ | ✅ | ✅ | ✅ | ❌ | ✅ |
| `get_definition_relationship_type()` | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| `simplify_definition_type()` | ❌ | ✅ | ✅ | ✅ | ✅ | ❌ | ✅ |
| `is_top_level_definition()` | ❌ | ✅ | ✅ | ✅ | ❌ | ❌ | ✅ |
| `create_imported_symbol_location()` | ❌ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| `create_imported_symbol_identifier()` | ❌ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |

*Ruby has `get_parent_fqn_from_parts()` which is semantically equivalent

## State/Fields Matrix

| Analyzer | State |
|----------|-------|
| Ruby | `expression_resolver: Option<ExpressionResolver>`, `stats: AnalyzerStats` |
| Python | None (zero-sized type) |
| Kotlin | `expression_resolver: KotlinExpressionResolver` |
| Java | `expression_resolver: ExpressionResolver` |
| TypeScript | None (zero-sized type) |
| Rust | None (zero-sized type) |
| CSharp | None (zero-sized type) |

## Method Details

### 1. `new()` - Constructor
**Present in:** All analyzers  
**Signature:** `pub fn new() -> Self`  
**Differences:** 
- Ruby, Kotlin, Java: Initialize expression resolvers
- Python, TypeScript, Rust, CSharp: Return `Self` (unit struct)
- Ruby: Also initializes stats

**Generic potential:** ⭐⭐⭐⭐⭐ (Easy to generalize with Default trait)

---

### 2. `process_definitions()`
**Present in:** All analyzers  
**Signature:** 
```rust
// Most analyzers:
pub fn process_definitions(
    &mut self,  // or &self for stateless
    file_result: &FileProcessingResult,
    relative_file_path: &str,
    definition_map: &mut HashMap<(String, String), (DefinitionNode, FqnType)>,
    relationships: &mut Vec<ConsolidatedRelationship>,
)

// Ruby returns Result<(), String>, others return ()
```

**Common logic:**
1. Get language-specific definitions via `file_result.definitions.iter_LANGUAGE()`
2. For each definition:
   - Convert FQN to string using language-specific function
   - Create `DefinitionNode`
   - Check for duplicates (warn if found)
   - Insert into `definition_map`
   - If top-level, create `FileDefines` relationship

**Differences:**
- FQN-to-string conversion function varies (ruby_fqn_to_string, python_fqn_to_string, etc.)
- Top-level detection logic varies
- Some skip certain definition types (Java skips LocalVariable/Parameter/Field)
- Ruby adds definitions to expression resolver
- Kotlin/Java add to expression resolver

**Generic potential:** ⭐⭐⭐⭐ (High - structure is identical, only type parameters differ)

---

### 3. `process_imports()`
**Present in:** Python, Kotlin, Java, TypeScript, Rust, CSharp  
**NOT present in:** Ruby (uses different mechanism)  
**Signature:**
```rust
pub fn process_imports(
    &mut self,  // or &self
    file_result: &FileProcessingResult,
    relative_file_path: &str,
    imported_symbol_map: &mut HashMap<(String, String), Vec<ImportedSymbolNode>>,
    relationships: &mut Vec<ConsolidatedRelationship>,
)
```

**Common logic:**
1. Get language-specific imports via `file_result.imported_symbols.iter_LANGUAGE()`
2. For each import:
   - Create `ImportedSymbolLocation` (nearly identical across all)
   - Create `ImportIdentifier` (nearly identical across all)
   - Create `ImportedSymbolNode`
   - Insert into `imported_symbol_map` (key structure varies)
   - Create `FileImports` relationship

**Differences:**
- HashMap key structure varies:
  - Python: `(scope_fqn_string, file_path)`
  - Kotlin/Java: `(full_import_path, file_path)`
  - Rust: `(import_fqn_string, file_path)`
  - CSharp: `(import_path, file_path)`
  - TypeScript: `(scope_fqn_string, file_path)`
- Kotlin/Java add imports to expression resolver

**Generic potential:** ⭐⭐⭐⭐ (High - very similar structure)

---

### 4. `add_definition_relationships()`
**Present in:** All analyzers  
**Signature varies but concept identical:**
```rust
// Minimal version (Ruby, Kotlin, Java, CSharp):
pub fn add_definition_relationships(
    &self,
    definition_map: &HashMap<(String, String), (DefinitionNode, FqnType)>,
    relationships: &mut Vec<ConsolidatedRelationship>,
)

// Extended version (Python, TypeScript, Rust):
pub fn add_definition_relationships(
    &self,
    definition_map: &HashMap<(String, String), (DefinitionNode, FqnType)>,
    imported_symbol_map: &HashMap<(String, String), Vec<ImportedSymbolNode>>,
    relationships: &mut Vec<ConsolidatedRelationship>,
)
```

**Common logic:**
1. Iterate through all definitions
2. Get parent FQN
3. Find parent definition in map
4. Determine relationship type using `get_definition_relationship_type()`
5. Create and push relationship

**Differences:**
- Python, TypeScript also handle definition-to-imported-symbol relationships
- Rust has custom nested relationship logic

**Generic potential:** ⭐⭐⭐ (Medium - core logic same but variations exist)

---

### 5. `process_references()`
**Present in:** Ruby, Python, Kotlin, Java, TypeScript  
**NOT present in:** Rust, CSharp (don't extract references yet)  

**This is the MOST DIVERGENT method:**

**Ruby:**
```rust
pub fn process_references(
    &mut self,
    references: &References,
    file_path: &str,
    relationships: &mut Vec<ConsolidatedRelationship>,
)
// Delegates to expression_resolver with type inference
```

**Python:**
```rust
pub fn process_references(
    &self,
    file_references: &Option<References>,
    relative_file_path: &str,
    definition_map: &HashMap<...>,
    imported_symbol_map: &HashMap<...>,
    relationships: &mut Vec<ConsolidatedRelationship>,
    imported_symbol_to_imported_symbols: &HashMap<...>,
    imported_symbol_to_definitions: &HashMap<...>,
    imported_symbol_to_files: &HashMap<...>,
)
// Complex partial resolution with recursive symbol traversal
```

**Kotlin/Java:**
```rust
pub fn process_references(
    &self,  // or &mut self for Java
    file_references: &References,
    relative_file_path: &str,
    relationships: &mut Vec<ConsolidatedRelationship>,
)
// Delegates to expression_resolver
```

**TypeScript:**
```rust
pub fn process_references(
    &self,
    file_references: &Option<References>,
    relative_file_path: &str,
    relationships: &mut Vec<ConsolidatedRelationship>,
)
// Simpler direct resolution
```

**Generic potential:** ⭐ (Low - too language-specific)

---

### 6. `get_parent_fqn_string()`
**Present in:** Python, Kotlin, Java, TypeScript, CSharp  
**Ruby variant:** `get_parent_fqn_from_parts()`  
**Rust:** Uses different approach (nested relationship traversal)

**Signature:**
```rust
fn get_parent_fqn_string(&self, fqn: &FqnType) -> Option<String>
```

**Common logic (nearly identical across all):**
1. Match on language-specific FQN type
2. Check if length <= 1 (return None if so)
3. Take all parts except last
4. Join with language-specific separator:
   - Ruby: `::`
   - Python: `.` (with special handling for `#`)
   - Kotlin, Java, CSharp: `.`
   - TypeScript: `::`

**Generic potential:** ⭐⭐⭐⭐⭐ (Very high - almost identical logic)

---

### 7. `get_definition_relationship_type()`
**Present in:** All analyzers  
**Signature:**
```rust
fn get_definition_relationship_type(
    &self,
    parent_type: &DefinitionType,
    child_type: &DefinitionType,
) -> Option<RelationshipType>
```

**Common logic:**
1. Often calls `simplify_definition_type()` first
2. Match on (parent_type, child_type) tuple
3. Return appropriate `RelationshipType`

**Differences:**
- Match arms vary based on language semantics
- Ruby: Class/Module relationships
- Python: Class/Function/Method/Lambda relationships
- Kotlin: Class/Interface/Function/Property relationships
- Java: Class/Interface/Method/Lambda relationships
- TypeScript: Class/Function/Method/Interface relationships
- CSharp: Class/Interface/Method/Property relationships

**Generic potential:** ⭐⭐ (Low - highly language-specific)

---

### 8. `simplify_definition_type()`
**Present in:** Python, Kotlin, Java, TypeScript, CSharp  
**NOT present in:** Ruby, Rust

**Signature:**
```rust
// Python, Kotlin, Java, TypeScript:
fn simplify_definition_type(&self, definition_type: &DefinitionType) -> Option<DefinitionType>

// CSharp version also returns Option
```

**Purpose:** Normalize decorated/variant types to base types
- Python: `DecoratedClass` → `Class`, `AsyncMethod` → `Method`
- Kotlin: `DataClass` → `Class`, `ValueClass` → `Class`
- Java: `Enum` → `Class`, `Constructor` → `Method`
- TypeScript: `NamedClassExpression` → `Class`
- CSharp: `Struct` → `Class`, `Record` → `Class`

**Generic potential:** ⭐⭐⭐ (Medium - pattern is similar but mappings differ)

---

### 9. `is_top_level_definition()`
**Present in:** Python, Kotlin, Java, CSharp  
**NOT present in:** Ruby, TypeScript (inline logic), Rust

**Signature:**
```rust
fn is_top_level_definition(&self, fqn: &LanguageFqn) -> bool
```

**Common logic:**
- Python: `fqn.len() == 1`
- Kotlin: `fqn.len() == 1 || (fqn.len() == 2 && fqn[0].node_type == Package)`
- Java: `fqn.len() == 1 || (fqn.len() == 2 && fqn[0].node_type == Package)`
- CSharp: `fqn.len() == 1 || (fqn.len() == 2 && fqn[0].node_type == Namespace)`

**Generic potential:** ⭐⭐⭐⭐ (High - very similar pattern)

---

### 10. `create_imported_symbol_location()`
**Present in:** Python, Kotlin, Java, TypeScript, Rust, CSharp  
**NOT present in:** Ruby

**Signature:**
```rust
fn create_imported_symbol_location(
    &self,
    imported_symbol: &LanguageImportInfo,
    file_path: &str,
) -> ImportedSymbolLocation
```

**Logic (IDENTICAL across all languages):**
```rust
ImportedSymbolLocation {
    file_path: file_path.to_string(),
    start_byte: imported_symbol.range.byte_offset.0 as i64,
    end_byte: imported_symbol.range.byte_offset.1 as i64,
    start_line: imported_symbol.range.start.line as i32,
    end_line: imported_symbol.range.end.line as i32,
    start_col: imported_symbol.range.start.column as i32,
    end_col: imported_symbol.range.end.column as i32,
}
```

**Generic potential:** ⭐⭐⭐⭐⭐ (Perfect candidate - 100% identical)

---

### 11. `create_imported_symbol_identifier()`
**Present in:** Python, Kotlin, Java, TypeScript, Rust, CSharp  
**NOT present in:** Ruby

**Signature:**
```rust
fn create_imported_symbol_identifier(
    &self,
    imported_symbol: &LanguageImportInfo,
) -> Option<ImportIdentifier>
```

**Logic (IDENTICAL across all languages):**
```rust
if imported_symbol.identifier.is_some() {
    Some(ImportIdentifier {
        name: imported_symbol.identifier.as_ref().unwrap().name.clone(),
        alias: imported_symbol.identifier.as_ref().unwrap().alias.clone(),
    })
} else {
    None
}
```

**Generic potential:** ⭐⭐⭐⭐⭐ (Perfect candidate - 100% identical)

---

## Summary of Generalization Opportunities

### High Priority (Easy wins with major impact):

1. **`create_imported_symbol_location()`** - Identical across 6 analyzers
2. **`create_imported_symbol_identifier()`** - Identical across 6 analyzers
3. **`get_parent_fqn_string()`** - Nearly identical across 6 analyzers (only separator differs)

### Medium Priority (Good structure, some variation):

4. **`process_definitions()`** - Same structure, different type parameters
5. **`process_imports()`** - Same structure, minor key differences
6. **`is_top_level_definition()`** - Similar logic with minor variations
7. **`add_definition_relationships()`** - Core logic same, some extensions

### Low Priority (Too language-specific):

8. **`process_references()`** - Varies wildly across languages
9. **`get_definition_relationship_type()`** - Language semantics differ
10. **`simplify_definition_type()`** - Language-specific mappings

## Recommendations

### Phase 1: Extract Common Utilities (Low Risk, High Value)
Create a shared `analyzer_utils` module with:
- Generic `create_imported_symbol_location<T>(info: &T, path: &str)` where T has `.range`
- Generic `create_imported_symbol_identifier<T>(info: &T)` where T has `.identifier`
- Generic `get_parent_fqn_parts<F>(fqn: &F, separator: &str)` with language-specific separator

**Benefit:** Eliminates ~200 lines of duplicated code immediately

### Phase 2: Common Interface (Medium Risk, Medium Value)
Create a `LanguageAnalyzer` trait with required methods:
```rust
trait LanguageAnalyzer {
    fn process_definitions(...) -> Result<(), String>;
    fn process_imports(...);
    fn add_definition_relationships(...);
    // etc.
}
```

**Benefit:** Enforces consistent API, enables generic code over analyzers

### Phase 3: Generic Implementation (High Risk, High Value)
Move to `Analyzer<L: LanguageSemantics>` design as shown in prototype.

**Benefit:** Maximum code reuse, but requires significant refactoring

### Decision Criteria:
- Start with Phase 1 (low risk, immediate payoff)
- Evaluate success before moving to Phase 2
- Only pursue Phase 3 if adding many new languages

