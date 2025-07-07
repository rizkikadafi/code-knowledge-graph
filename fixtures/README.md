# TypeScript Analyzer and Next.js Extractor Implementation

This directory contains fixtures and implementation for the extensible extractor system with TypeScript support and Next.js API route extraction.

## Implementation Overview

### Phase 1: TypeScript Analyzer ✅

- **Location**: `crates/indexer/src/analysis/typescript.rs`
- **Purpose**: Parse TypeScript/JavaScript files and extract definitions using `parser-core`
- **Features**:
  - Uses existing `parser-core` TypeScript support
  - Extracts functions, classes, interfaces, and exports
  - Integrates with unified definition system

### Phase 2: Extractor Engine ✅

- **Location**: `crates/indexer/src/analysis/extractors/`
- **Components**:
  - `model.rs`: TOML configuration data structures
  - `runner.rs`: Execution engine for TOML extractors
- **Features**:
  - TOML-based rule definitions
  - Template variable replacement
  - Next.js route path extraction
  - Custom node/relationship creation

### Phase 3: Integration ✅

- **Modified Files**:
  - `crates/indexer/src/analysis/mod.rs`: Added TypeScript analyzer to analysis service
  - `crates/indexer/src/writer.rs`: Support for writing custom nodes/relationships
- **Features**:
  - Unified definition type system (Ruby + TypeScript)
  - Automatic extractor loading from `extractors/` directory
  - Custom Parquet file generation

## Fixtures Structure

```
fixtures/
├── test-repo/                    # Existing Ruby fixtures
│   ├── app/models/
│   ├── lib/
│   └── main.rb
├── nextjs-project/               # New TypeScript/Next.js fixtures
│   ├── app/api/                  # App Router API routes
│   │   ├── users/route.ts
│   │   ├── users/[id]/route.ts
│   │   └── auth/login/route.ts
│   ├── pages/api/                # Pages API routes
│   │   ├── legacy/users.ts
│   │   └── products/[id].ts
│   ├── components/               # React components
│   │   └── UserCard.tsx
│   ├── services/                 # Service classes
│   │   └── userService.ts
│   ├── lib/utils/               # Utility functions
│   │   └── api.ts
│   └── extractors/              # Extractor configurations
│       └── nextjs-routes.toml
└── test_extractor.rs            # Test script
```

## Extractor Configuration

The TOML extractor configuration supports multiple rule types:

### Next.js App Router API Routes

```toml
[[rule]]
name = "nextjs-app-api-routes"
description = "Extract Next.js App Router API route endpoints"

[rule.match]
type = "export_declaration"
file_pattern = "app/api/.*/route\\.(ts|js)"
export_names = ["GET", "POST", "PUT", "DELETE", "PATCH"]

[rule.create]
type = "custom_node"
label = "API_ENDPOINT"

[rule.create.properties]
method = "{{ export_name }}"
route_path = "{{ file_path | extract_nextjs_route_path }}"
file_path = "{{ file_path }}"
router_type = "app"
```

### Next.js Pages API Routes

```toml
[[rule]]
name = "nextjs-pages-api-routes"
description = "Extract Next.js Pages API route endpoints"

[rule.match]
type = "export_declaration" 
file_pattern = "pages/api/.*\\.(ts|js)"
export_names = ["default"]

[rule.create]
type = "custom_node"
label = "API_ENDPOINT"

[rule.create.properties]
method = "ALL"
route_path = "{{ file_path | extract_nextjs_route_path }}"
file_path = "{{ file_path }}"
router_type = "pages"
```

## Template Variables

The extractor supports these template variables:

- `{{ export_name }}`: Name of the exported function
- `{{ definition_name }}`: Name of the definition
- `{{ file_path }}`: Relative file path
- `{{ file_path | extract_nextjs_route_path }}`: Next.js route path conversion

## Route Path Conversion

The system automatically converts file paths to Next.js routes:

- `app/api/users/route.ts` → `/api/users`
- `app/api/users/[id]/route.ts` → `/api/users/[id]`
- `pages/api/users.ts` → `/api/users`
- `pages/api/products/[id].ts` → `/api/products/[id]`

## Testing

Run the test script to verify the implementation:

```bash
cargo run --bin test_extractor
cargo test --package indexer
```

## Next Steps

1. **HTTP Server Integration**: Add endpoints to query custom nodes
2. **Frontend Integration**: Display API endpoints in the graph visualization
3. **Advanced Extractors**: Add support for React component relationships
4. **GEL Implementation**: Add the Graph Extractor Language for complex rules

## Example Output

When processing the fixtures, the system will create custom nodes like:

```json
{
  "label": "API_ENDPOINT",
  "nodes": [
    {
      "id": "fixtures/nextjs-project/app/api/users/route.ts::GET",
      "name": "GET",
      "properties": {
        "method": "GET",
        "route_path": "/api/users",
        "file_path": "fixtures/nextjs-project/app/api/users/route.ts",
        "router_type": "app"
      }
    }
  ]
}
```

This provides a structured representation of Next.js API routes that can be queried and visualized in the knowledge graph. 