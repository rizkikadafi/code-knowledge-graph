-- DuckDB Graph-like Queries for Knowledge Graph
-- Based on schema from crates/database/src/schema/init.rs
-- Database: knowledge_graph.duckdb
--
-- Node Tables:
--   - DirectoryNode (id, path, absolute_path, repository_name, name)
--   - FileNode (id, path, absolute_path, language, repository_name, extension, name)
--   - DefinitionNode (id, fqn, name, definition_type, primary_file_path, byte/line/col positions, total_locations)
--   - ImportedSymbolNode (id, import_type, import_path, name, alias, file_path, byte/line/col positions)
--
-- Relationship Tables:
--   - DirectoryNodeToDirectoryNode (source_id, target_id, type, source location fields)
--   - DirectoryNodeToFileNode (source_id, target_id, type, source location fields)
--   - FileNodeToDefinitionNode (source_id, target_id, type, source location fields)
--   - FileNodeToImportedSymbolNode (source_id, target_id, type, source location fields)
--   - DefinitionNodeToDefinitionNode (source_id, target_id, type, source location fields)
--   - DefinitionNodeToImportedSymbolNode (source_id, target_id, type, source location fields)

-- ============================================================================
-- BASIC 1-HOP QUERIES
-- ============================================================================

-- Q1: Get all files in a specific directory
-- Cypher equivalent: MATCH (d:Directory)-[:DIR_CONTAINS_FILE]->(f:File) WHERE d.path = '/src' RETURN f
SELECT
    f.id,
    f.name,
    f.path,
    f.language,
    f.extension
FROM DirectoryNode d
JOIN DirectoryNodeToFileNode rel ON d.id = rel.source_id
JOIN FileNode f ON rel.target_id = f.id
WHERE d.path = '/src'
ORDER BY f.name;

-- Q2: Get all definitions in a specific file
-- Cypher equivalent: MATCH (f:File)-[:FILE_DEFINES]->(def:Definition) WHERE f.path = 'src/main.rs' RETURN def
SELECT
    def.id,
    def.name,
    def.fqn,
    def.definition_type,
    def.start_line,
    def.end_line
FROM FileNode f
JOIN FileNodeToDefinitionNode rel ON f.id = rel.source_id
JOIN DefinitionNode def ON rel.target_id = def.id
WHERE f.path = 'src/main.rs'
ORDER BY def.start_line;

-- Q3: Get all imports in a file
-- Cypher equivalent: MATCH (f:File)-[:FILE_IMPORTS]->(imp:ImportedSymbol) WHERE f.path = 'src/lib.rs' RETURN imp
SELECT
    imp.id,
    imp.name,
    imp.import_type,
    imp.import_path,
    imp.alias,
    imp.start_line
FROM FileNode f
JOIN FileNodeToImportedSymbolNode rel ON f.id = rel.source_id
JOIN ImportedSymbolNode imp ON rel.target_id = imp.id
WHERE f.path = 'src/lib.rs'
ORDER BY imp.start_line;

-- ============================================================================
-- 2-HOP QUERIES
-- ============================================================================

-- Q4: Find all definitions that a file's imports resolve to
-- Cypher: MATCH (f:File)-[:FILE_IMPORTS]->(imp:ImportedSymbol)-[:IMPORTED_SYMBOL_TO_DEFINITION]->(def:Definition)
--         WHERE f.path = 'src/main.rs' RETURN f, imp, def
SELECT
    f.path as file_path,
    imp.name as import_name,
    imp.import_path,
    def.fqn as resolved_definition,
    def.definition_type,
    def.primary_file_path as definition_location
FROM FileNode f
JOIN FileNodeToImportedSymbolNode rel1 ON f.id = rel1.source_id
JOIN ImportedSymbolNode imp ON rel1.target_id = imp.id
LEFT JOIN DefinitionNodeToImportedSymbolNode rel2 ON imp.id = rel2.target_id
LEFT JOIN DefinitionNode def ON rel2.source_id = def.id
WHERE f.path = 'src/main.rs'
ORDER BY imp.start_line;

-- Q5: Find all files that contain definitions of a specific type (e.g., 'function')
-- Cypher: MATCH (f:File)-[:FILE_DEFINES]->(def:Definition)
--         WHERE def.definition_type = 'function' RETURN f, count(def) as function_count
SELECT
    f.path,
    f.name,
    f.language,
    count(def.id) as function_count
FROM FileNode f
JOIN FileNodeToDefinitionNode rel ON f.id = rel.source_id
JOIN DefinitionNode def ON rel.target_id = def.id
WHERE def.definition_type = 'function'
GROUP BY f.id, f.path, f.name, f.language
ORDER BY function_count DESC;

-- Q6: Find files in a directory tree (recursive directory traversal)
-- Cypher: MATCH (root:Directory)-[:DIR_CONTAINS_DIR*0..]->(d:Directory)-[:DIR_CONTAINS_FILE]->(f:File)
--         WHERE root.path = '/src' RETURN f
WITH RECURSIVE dir_tree AS (
    -- Base case: start directory
    SELECT id, path, name
    FROM DirectoryNode
    WHERE path = '/src'

    UNION ALL

    -- Recursive case: subdirectories
    SELECT d.id, d.path, d.name
    FROM DirectoryNode d
    JOIN DirectoryNodeToDirectoryNode rel ON d.id = rel.target_id
    JOIN dir_tree dt ON rel.source_id = dt.id
)
SELECT DISTINCT
    f.id,
    f.name,
    f.path,
    f.language,
    f.extension
FROM dir_tree dt
JOIN DirectoryNodeToFileNode rel ON dt.id = rel.source_id
JOIN FileNode f ON rel.target_id = f.id
ORDER BY f.path;

-- Q7: Find all definitions that reference another definition (e.g., method calls, inheritance)
-- Cypher: MATCH (def1:Definition)-[:DEFINES_DEFINITION]->(def2:Definition)
--         WHERE def1.name = 'MyClass' RETURN def2
SELECT
    def1.name as source_definition,
    def1.fqn as source_fqn,
    def1.definition_type as source_type,
    rel.type as relationship_type,
    def2.name as target_definition,
    def2.fqn as target_fqn,
    def2.definition_type as target_type,
    def2.primary_file_path as target_file
FROM DefinitionNode def1
JOIN DefinitionNodeToDefinitionNode rel ON def1.id = rel.source_id
JOIN DefinitionNode def2 ON rel.target_id = def2.id
WHERE def1.name = 'MyClass'
ORDER BY def2.name;

-- ============================================================================
-- 3-HOP QUERIES
-- ============================================================================

-- Q8: Find all definitions that are imported by files in a specific directory
-- Cypher: MATCH (d:Directory)-[:DIR_CONTAINS_FILE]->(f:File)-[:FILE_IMPORTS]->(imp:ImportedSymbol)-[:IMPORTED_SYMBOL_TO_DEFINITION]->(def:Definition)
--         WHERE d.path = '/src/services' RETURN DISTINCT def
SELECT DISTINCT
    d.path as directory_path,
    f.name as file_name,
    f.path as file_path,
    imp.name as import_name,
    def.fqn as definition_fqn,
    def.definition_type,
    def.primary_file_path as definition_file
FROM DirectoryNode d
JOIN DirectoryNodeToFileNode rel1 ON d.id = rel1.source_id
JOIN FileNode f ON rel1.target_id = f.id
JOIN FileNodeToImportedSymbolNode rel2 ON f.id = rel2.source_id
JOIN ImportedSymbolNode imp ON rel2.target_id = imp.id
LEFT JOIN DefinitionNodeToImportedSymbolNode rel3 ON imp.id = rel3.target_id
LEFT JOIN DefinitionNode def ON rel3.source_id = def.id
WHERE d.path = '/src/services'
ORDER BY f.path, imp.name;

-- Q9: Find transitive dependencies - definitions that depend on other definitions
-- Cypher: MATCH (def1:Definition)-[:DEFINES_DEFINITION]->(def2:Definition)-[:DEFINES_DEFINITION]->(def3:Definition)
--         WHERE def1.name = 'ApiController' RETURN def1, def2, def3
SELECT
    def1.name as level1_definition,
    def1.fqn as level1_fqn,
    def2.name as level2_definition,
    def2.fqn as level2_fqn,
    def3.name as level3_definition,
    def3.fqn as level3_fqn,
    def3.primary_file_path as level3_file
FROM DefinitionNode def1
JOIN DefinitionNodeToDefinitionNode rel1 ON def1.id = rel1.source_id
JOIN DefinitionNode def2 ON rel1.target_id = def2.id
JOIN DefinitionNodeToDefinitionNode rel2 ON def2.id = rel2.source_id
JOIN DefinitionNode def3 ON rel2.target_id = def3.id
WHERE def1.name = 'ApiController'
ORDER BY def2.name, def3.name;

-- Q10: Cross-file dependency chain - File -> Definition -> Definition in another file
-- Cypher: MATCH (f1:File)-[:FILE_DEFINES]->(def1:Definition)-[:DEFINES_DEFINITION]->(def2:Definition)<-[:FILE_DEFINES]-(f2:File)
--         WHERE f1.path = 'src/main.rs' RETURN f1, def1, def2, f2
SELECT
    f1.path as source_file,
    def1.name as source_definition,
    def1.fqn as source_fqn,
    rel.type as relationship_type,
    def2.name as target_definition,
    def2.fqn as target_fqn,
    f2.path as target_file
FROM FileNode f1
JOIN FileNodeToDefinitionNode rel1 ON f1.id = rel1.source_id
JOIN DefinitionNode def1 ON rel1.target_id = def1.id
JOIN DefinitionNodeToDefinitionNode rel ON def1.id = rel.source_id
JOIN DefinitionNode def2 ON rel.target_id = def2.id
JOIN FileNodeToDefinitionNode rel2 ON def2.id = rel2.target_id
JOIN FileNode f2 ON rel2.source_id = f2.id
WHERE f1.path = 'src/main.rs' AND f1.id != f2.id
ORDER BY f1.path, def1.name, f2.path;

-- ============================================================================
-- VARIABLE LENGTH PATH QUERIES (Cypher-style)
-- ============================================================================

-- Q11: Find all directories at any depth under a root directory (BFS style)
-- Cypher: MATCH (root:Directory)-[:DIR_CONTAINS_DIR*1..]->(child:Directory)
--         WHERE root.path = '/src' RETURN child
WITH RECURSIVE dir_hierarchy AS (
    -- Base: root directory
    SELECT
        id,
        path,
        name,
        0 as depth,
        path as root_path
    FROM DirectoryNode
    WHERE path = '/src'

    UNION ALL

    -- Recursive: all child directories
    SELECT
        d.id,
        d.path,
        d.name,
        dh.depth + 1,
        dh.root_path
    FROM DirectoryNode d
    JOIN DirectoryNodeToDirectoryNode rel ON d.id = rel.target_id
    JOIN dir_hierarchy dh ON rel.source_id = dh.id
    WHERE dh.depth < 10  -- Limit recursion depth
)
SELECT
    path,
    name,
    depth,
    root_path
FROM dir_hierarchy
WHERE depth > 0  -- Exclude root
ORDER BY depth, path;

-- Q12: Shortest path between two definitions (using transitive closure)
-- Cypher: MATCH path = shortestPath((def1:Definition)-[:DEFINES_DEFINITION*]-(def2:Definition))
--         WHERE def1.name = 'SourceDef' AND def2.name = 'TargetDef' RETURN path
WITH RECURSIVE def_paths AS (
    -- Base: start definition
    SELECT
        id,
        name,
        fqn,
        [id] as path,
        0 as distance
    FROM DefinitionNode
    WHERE name = 'SourceDef'

    UNION ALL

    -- Recursive: follow definition relationships
    SELECT
        d.id,
        d.name,
        d.fqn,
        list_concat(dp.path, [d.id]),
        dp.distance + 1
    FROM DefinitionNode d
    JOIN DefinitionNodeToDefinitionNode rel ON d.id = rel.target_id
    JOIN def_paths dp ON rel.source_id = dp.id
    WHERE list_contains(dp.path, d.id) = false  -- Avoid cycles
        AND dp.distance < 5  -- Limit path length
)
SELECT
    name,
    fqn,
    path,
    distance
FROM def_paths
WHERE name = 'TargetDef'
ORDER BY distance
LIMIT 1;

-- ============================================================================
-- AGGREGATION & ANALYSIS QUERIES (Graph metrics)
-- ============================================================================

-- Q13: Count incoming and outgoing relationships for each definition (in/out degree)
-- Cypher: MATCH (def:Definition)
--         OPTIONAL MATCH (def)-[out:DEFINES_DEFINITION]->()
--         OPTIONAL MATCH ()-[in:DEFINES_DEFINITION]->(def)
--         RETURN def.name, count(DISTINCT out) as out_degree, count(DISTINCT in) as in_degree
SELECT
    def.name,
    def.fqn,
    def.definition_type,
    count(DISTINCT out_rel.target_id) as out_degree,
    count(DISTINCT in_rel.source_id) as in_degree,
    count(DISTINCT out_rel.target_id) + count(DISTINCT in_rel.source_id) as total_degree
FROM DefinitionNode def
LEFT JOIN DefinitionNodeToDefinitionNode out_rel ON def.id = out_rel.source_id
LEFT JOIN DefinitionNodeToDefinitionNode in_rel ON def.id = in_rel.target_id
GROUP BY def.id, def.name, def.fqn, def.definition_type
ORDER BY total_degree DESC
LIMIT 20;

-- Q14: Find "hub" files - files with many definitions
-- Cypher: MATCH (f:File)-[:FILE_DEFINES]->(def:Definition)
--         RETURN f.path, count(def) as definition_count ORDER BY definition_count DESC
SELECT
    f.path,
    f.name,
    f.language,
    count(def.id) as definition_count,
    SUM(CASE WHEN def.definition_type = 'function' THEN 1 ELSE 0 END) as function_count,
    SUM(CASE WHEN def.definition_type = 'class' THEN 1 ELSE 0 END) as class_count,
    SUM(CASE WHEN def.definition_type = 'method' THEN 1 ELSE 0 END) as method_count
FROM FileNode f
JOIN FileNodeToDefinitionNode rel ON f.id = rel.source_id
JOIN DefinitionNode def ON rel.target_id = def.id
GROUP BY f.id, f.path, f.name, f.language
ORDER BY definition_count DESC
LIMIT 20;

-- Q15: Find "coupling" between files (files that share many imports)
-- Cypher: MATCH (f1:File)-[:FILE_IMPORTS]->(imp:ImportedSymbol)<-[:FILE_IMPORTS]-(f2:File)
--         WHERE f1 != f2 RETURN f1.path, f2.path, count(imp) as shared_imports
SELECT
    f1.path as file1,
    f2.path as file2,
    count(DISTINCT imp1.import_path) as shared_import_paths,
    list_agg(DISTINCT imp1.name) as shared_symbols
FROM FileNode f1
JOIN FileNodeToImportedSymbolNode rel1 ON f1.id = rel1.source_id
JOIN ImportedSymbolNode imp1 ON rel1.target_id = imp1.id
JOIN ImportedSymbolNode imp2 ON imp1.import_path = imp2.import_path
JOIN FileNodeToImportedSymbolNode rel2 ON imp2.id = rel2.target_id
JOIN FileNode f2 ON rel2.source_id = f2.id
WHERE f1.id < f2.id  -- Avoid duplicates and self-loops
GROUP BY f1.id, f1.path, f2.id, f2.path
HAVING shared_import_paths > 2
ORDER BY shared_import_paths DESC
LIMIT 20;

-- Q16: Find strongly connected components (definitions that reference each other)
-- Note: This is a simplified version - true SCC requires more complex recursive queries
SELECT
    def1.name as def1_name,
    def1.fqn as def1_fqn,
    def2.name as def2_name,
    def2.fqn as def2_fqn
FROM DefinitionNode def1
JOIN DefinitionNodeToDefinitionNode rel1 ON def1.id = rel1.source_id
JOIN DefinitionNode def2 ON rel1.target_id = def2.id
JOIN DefinitionNodeToDefinitionNode rel2 ON def2.id = rel2.source_id
WHERE rel2.target_id = def1.id  -- Cycle detected
ORDER BY def1.name, def2.name;

-- ============================================================================
-- PATTERN MATCHING QUERIES (Complex graph patterns)
-- ============================================================================

-- Q17: Find "orphan" definitions - definitions not imported or referenced by anything
-- Cypher: MATCH (def:Definition)
--         WHERE NOT ()-[:IMPORTED_SYMBOL_TO_DEFINITION]->(def)
--         AND NOT ()-[:DEFINES_DEFINITION]->(def)
--         RETURN def
SELECT
    def.id,
    def.name,
    def.fqn,
    def.definition_type,
    def.primary_file_path
FROM DefinitionNode def
LEFT JOIN DefinitionNodeToImportedSymbolNode imp_rel ON def.id = imp_rel.source_id
LEFT JOIN DefinitionNodeToDefinitionNode def_rel ON def.id = def_rel.target_id
WHERE imp_rel.source_id IS NULL AND def_rel.source_id IS NULL
ORDER BY def.primary_file_path, def.name;

-- Q18: Find "entry points" - files with no incoming imports (potential main/root files)
-- Cypher: MATCH (f:File)
--         WHERE NOT ()-[:IMPORTED_SYMBOL_TO_FILE]->(f)
--         RETURN f
-- Note: This query assumes there's an ImportedSymbolNodeToFileNode relationship
-- If that doesn't exist in the schema, this query may need adjustment
SELECT
    f.id,
    f.path,
    f.name,
    f.language,
    count(def.id) as definition_count
FROM FileNode f
LEFT JOIN FileNodeToDefinitionNode def_rel ON f.id = def_rel.source_id
LEFT JOIN DefinitionNode def ON def_rel.target_id = def.id
GROUP BY f.id, f.path, f.name, f.language
ORDER BY definition_count DESC;

-- Q19: Find circular import patterns (imports that form cycles)
-- Note: This finds potential 2-hop cycles through file imports
SELECT DISTINCT
    f1.path as file1,
    f2.path as file2,
    'potential_circular_import' as pattern
FROM FileNode f1
-- f1 imports something from f2
JOIN FileNodeToImportedSymbolNode rel1 ON f1.id = rel1.source_id
JOIN ImportedSymbolNode imp1 ON rel1.target_id = imp1.id
-- f2 imports something from f1 (simplified - would need file resolution)
JOIN FileNodeToImportedSymbolNode rel2 ON f2.id = rel2.source_id
JOIN ImportedSymbolNode imp2 ON rel2.target_id = imp2.id
WHERE f1.id != f2.id
    AND imp1.import_path = imp2.import_path
ORDER BY f1.path, f2.path;

-- ============================================================================
-- SUBGRAPH EXTRACTION QUERIES
-- ============================================================================

-- Q20: Extract complete subgraph for a specific file (file + all its definitions + their relationships)
-- Cypher: MATCH (f:File {path: 'src/lib.rs'})-[:FILE_DEFINES]->(def:Definition)
--         OPTIONAL MATCH (def)-[r:DEFINES_DEFINITION]->(related:Definition)
--         RETURN f, def, r, related
WITH target_defs AS (
    SELECT def.id
    FROM FileNode f
    JOIN FileNodeToDefinitionNode rel ON f.id = rel.source_id
    JOIN DefinitionNode def ON rel.target_id = def.id
    WHERE f.path = 'src/lib.rs'
)
SELECT
    def1.name as source_def,
    def1.definition_type as source_type,
    rel.type as relationship,
    def2.name as target_def,
    def2.definition_type as target_type,
    def2.primary_file_path as target_file
FROM target_defs td
JOIN DefinitionNode def1 ON td.id = def1.id
LEFT JOIN DefinitionNodeToDefinitionNode rel ON def1.id = rel.source_id
LEFT JOIN DefinitionNode def2 ON rel.target_id = def2.id
ORDER BY def1.name, def2.name;

-- Q21: Find all transitive dependencies of a module (definitions reachable from a starting definition)
WITH RECURSIVE dep_tree AS (
    -- Base: start with a specific definition
    SELECT
        def.id,
        def.name,
        def.fqn,
        def.definition_type,
        0 as depth,
        def.name as path
    FROM DefinitionNode def
    WHERE def.name = 'main'

    UNION ALL

    -- Recursive: follow all definition dependencies
    SELECT
        d.id,
        d.name,
        d.fqn,
        d.definition_type,
        dt.depth + 1,
        dt.path || ' -> ' || d.name
    FROM DefinitionNode d
    JOIN DefinitionNodeToDefinitionNode rel ON d.id = rel.target_id
    JOIN dep_tree dt ON rel.source_id = dt.id
    WHERE dt.depth < 5  -- Limit depth
)
SELECT DISTINCT
    name,
    fqn,
    definition_type,
    min(depth) as min_depth,
    any_value(path) as example_path
FROM dep_tree
GROUP BY id, name, fqn, definition_type
ORDER BY min_depth, name;

-- ============================================================================
-- SPECIALIZED CYPHER-LIKE OPERATIONS
-- ============================================================================

-- Q22: All paths between two files (through imports and definitions)
-- Cypher: MATCH path = (f1:File)-[*]-(f2:File)
--         WHERE f1.path = 'src/main.rs' AND f2.path = 'src/lib.rs'
--         RETURN path LIMIT 10
-- Note: This is complex in SQL - showing a simplified 3-hop version
SELECT
    f1.path as start_file,
    'imports' as hop1_type,
    imp.name as hop1_node,
    'resolves_to' as hop2_type,
    def.name as hop2_node,
    'defined_in' as hop3_type,
    f2.path as end_file
FROM FileNode f1
JOIN FileNodeToImportedSymbolNode rel1 ON f1.id = rel1.source_id
JOIN ImportedSymbolNode imp ON rel1.target_id = imp.id
LEFT JOIN DefinitionNodeToImportedSymbolNode rel2 ON imp.id = rel2.target_id
LEFT JOIN DefinitionNode def ON rel2.source_id = def.id
LEFT JOIN FileNodeToDefinitionNode rel3 ON def.id = rel3.target_id
LEFT JOIN FileNode f2 ON rel3.source_id = f2.id
WHERE f1.path = 'src/main.rs' AND f2.path = 'src/lib.rs'
LIMIT 10;

-- Q23: Neighborhood query - all nodes within N hops of a definition
-- Cypher: MATCH (start:Definition {name: 'MyClass'})-[*1..2]-(neighbor)
--         RETURN DISTINCT neighbor
WITH RECURSIVE neighborhood AS (
    -- Start node
    SELECT
        id,
        name,
        fqn,
        definition_type,
        0 as distance
    FROM DefinitionNode
    WHERE name = 'MyClass'

    UNION ALL

    -- 1-hop neighbors
    SELECT DISTINCT
        d.id,
        d.name,
        d.fqn,
        d.definition_type,
        n.distance + 1
    FROM neighborhood n
    JOIN DefinitionNodeToDefinitionNode rel ON
        n.id = rel.source_id OR n.id = rel.target_id  -- Bidirectional
    JOIN DefinitionNode d ON
        (d.id = rel.target_id AND n.id = rel.source_id) OR
        (d.id = rel.source_id AND n.id = rel.target_id)
    WHERE n.distance < 2  -- 2 hops max
)
SELECT DISTINCT
    name,
    fqn,
    definition_type,
    min(distance) as distance
FROM neighborhood
WHERE distance > 0  -- Exclude start node
GROUP BY id, name, fqn, definition_type
ORDER BY distance, name;

-- Q24: PageRank-style query - find "important" definitions by reference count
-- Cypher: MATCH ()-[r:DEFINES_DEFINITION|IMPORTED_SYMBOL_TO_DEFINITION]->(def:Definition)
--         RETURN def.name, count(r) as importance ORDER BY importance DESC
SELECT
    def.name,
    def.fqn,
    def.definition_type,
    count(DISTINCT def_rel.source_id) as definition_references,
    count(DISTINCT imp_rel.source_id) as import_references,
    count(DISTINCT def_rel.source_id) + count(DISTINCT imp_rel.source_id) as total_references
FROM DefinitionNode def
LEFT JOIN DefinitionNodeToDefinitionNode def_rel ON def.id = def_rel.target_id
LEFT JOIN DefinitionNodeToImportedSymbolNode imp_rel ON def.id = imp_rel.source_id
GROUP BY def.id, def.name, def.fqn, def.definition_type
ORDER BY total_references DESC
LIMIT 50;

