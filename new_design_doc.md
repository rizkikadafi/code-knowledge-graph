# Design Doc: Extensible Extractor System for the Knowledge Graph

## Motivation

The Knowledge Graph is a powerful tool for understanding and analyzing codebases. However, its current capabilities are limited to the languages and frameworks that are explicitly supported by the core indexing pipeline. To unlock the full potential of the Knowledge Graph, we need to enable developers to extend it with their own custom knowledge.

This document outlines a plan for creating an extensible extractor system that will allow developers to define custom node and relationship types, enabling them to integrate their own language- or framework-specific knowledge into the graph. This will empower teams like GitLab Security to implement their own security-focused extractors, and will allow open-source developers to contribute extractors for their favorite frameworks.

## Goals and Non-Goals

### Goals

*   Create a flexible and extensible system for defining custom graph nodes and relationships.
*   Enable developers to create custom extractors using either declarative TOML configuration files or an imperative scripting language (GEL).
*   Integrate the new extensibility features seamlessly with the existing indexing pipeline.
*   Provide a clear and well-documented API for creating custom extractors.

### Non-Goals

*   This project will not focus on creating a large library of pre-built extractors. The focus is on creating the infrastructure for developers to create their own.
*   This project will not introduce a new query language for the Knowledge Graph. The existing Cypher query language will be used to query the custom nodes and relationships.

## Architecture

The extensible extractor system will be integrated into the existing indexing pipeline. The following diagram illustrates the proposed architecture:

```mermaid
graph TD
    subgraph "File Discovery"
        A[File Source] --> B{File Filter};
    end

    subgraph "Parsing"
        B --> C[Language Parser];
    end

    subgraph "Analysis"
        C --> D[Analysis Service];
        D --> E{Extractor Runner};
        E --> F[Custom Extractors];
        F --> G[Custom Nodes & Relationships];
        G --> D;
    end

    subgraph "Writing"
        D --> H[Writer Service];
        H --> I[Parquet Files];
        I --> J[Kuzu Database];
    end
```

The `Extractor Runner` will be a new component in the `Analysis Service`. It will be responsible for discovering, loading, and executing custom extractors. The custom extractors will be defined in a new `extractors` directory in the project root.

## Extractor Approaches: Declarative vs. Imperative

To provide both ease of use for common cases and power for complex scenarios, the system will support two methods for defining extractors: declarative TOML files and an imperative DSL called GEL.

### The Declarative Approach (TOML)

This approach is recommended for the majority of use cases. Users define *what* to match and *what* to create in a structured format.

*   **Pros:** Simple, easy to learn, and easy to validate. The rigid structure guides users and prevents errors.
*   **Cons:** Less flexible for complex logic. Multi-step or conditional traversals can become verbose or impossible to express.

### The Imperative Approach (GEL)

This approach provides a scripting language for defining extractors, offering maximum power and flexibility.

*   **Pros:** Extremely powerful. Allows for complex logic with loops, conditionals, and variables, making any kind of graph traversal possible.
*   **Cons:** Higher learning curve. Requires learning a custom DSL and has a higher implementation cost for tooling (parser, language server).

### Recommendation: A Hybrid System

The most effective system offers both. **TOML is the primary, recommended method** for its simplicity. **GEL serves as the "power-user" option** for the small number of highly complex rules that are not a good fit for a declarative format.

## Declarative Extractors (TOML)

TOML-based extractors are the recommended starting point. They operate on the structured analysis results provided by the existing indexing system, including:

- **File Analysis Results**: `FileNode`, `DirectoryNode` with metadata like language, path, extension
- **Definition Analysis**: `DefinitionNode` with FQN, type (`RubyDefinitionType`), and locations
- **Existing Relationships**: File-to-definition and definition-to-definition relationships
- **Language-Specific Data**: Currently `RubyDefinitionInfo` with parsed definitions and FQNs

### ActiveRecord Model Associations in TOML

```toml
# file: extractors/rails.toml

[[rule]]
name = "activerecord-has-many"
description = "Extract has_many associations from Rails models"

[rule.match]
type = "definition_node"
file_pattern = "app/models/.*\\.rb"
definition_type = "Class"
# Match definitions that contain method calls to has_many
contains_pattern = "has_many"

[rule.create]
type = "relationship"
from = "current_definition"
to = { find_model_by_association = "{{ extract_association_name() }}" }
label = "HAS_MANY"
properties = {
  association_name = "{{ extract_association_name() }}",
  source_file = "{{ current_definition.primary_file_path }}"
}

# Built-in resolver that extracts association names from Ruby code patterns
# The system would analyze the definition's content for has_many calls
```

### Connecting Nodes Across Files (TOML)

This more complex example shows how a declarative TOML can handle cross-file relationship creation by linking a Rails model callback to a service object.

```toml
# file: extractors/rails-services.toml

[[rule]]
name = "callback-triggers-service"
description = "Connect model callbacks to the services they trigger"

[rule.match]
type = "call_expression"
file_pattern = "app/models/.*\\.rb"
method_name = "after_create"

[rule.create]
type = "relationship"
from = "containing_class"
to = { find_services_in_callback = "callback_method" }
label = "TRIGGERS_SERVICE"
when = "target.file_path matches 'app/services/.*'"

# Built-in resolver: find_services_in_callback
# This tells the system: "find all services called within the callback method"
# The system handles the complex traversal automatically
```

### Pipeline-Style TOML (Alternative)

For cases where you need more control, you can use a pipeline-style approach:

```toml
# file: extractors/rails-complex.toml

[[rule]]
name = "view-rendering-chain"
description = "Connect controllers to all partials they render"

[rule.match]
type = "call_expression"
file_pattern = "app/controllers/.*\\.rb"
method_name = "render"

[rule.pipeline]
# Each step feeds into the next, like a functional pipeline
controller_action = "containing_method"
view_name = "first_argument"
controller_name = { transform = "controller_action.parent.name", remove_suffix = "Controller" }
view_path = { template = "app/views/{{ controller_name | lowercase }}/{{ view_name }}.html.erb" }
main_view = { find_file = "{{ view_path }}" }
partial_calls = { find_in_file = { file = "{{ main_view }}", type = "render_calls" } }
partials = { 
  map = "{{ partial_calls }}", 
  transform = { template = "app/views/{{ controller_name | lowercase }}/_{{ $ }}.html.erb" },
  resolve = "find_file"
}

[rule.create]
type = "relationship"
from = "{{ controller_action }}"
to = "{{ partials }}"
label = "RENDERS_PARTIAL"
```

### Simple Template-Based TOML

For the majority of cases, this ultra-simple approach works:

```toml
# file: extractors/activerecord.toml

[[rule]]
name = "has-many-association"

[rule.match]
type = "call_expression"
file_pattern = "app/models/.*\\.rb"
method_name = "has_many"

[rule.create]
type = "relationship"
from = "containing_class"
to = { find_model = "{{ first_argument | singularize | capitalize }}" }
label = "HAS_MANY"

[[rule]]
name = "belongs-to-association"

[rule.match]
type = "call_expression"
file_pattern = "app/models/.*\\.rb"
method_name = "belongs_to"

[rule.create]
type = "relationship"
from = "containing_class"
to = { find_model = "{{ first_argument | capitalize }}" }
label = "BELONGS_TO"
```

This approach is much cleaner because:
- **No actions array** - just describe what you want to create
- **Built-in resolvers** - the system provides smart resolvers like `find_services_in_callback`
- **Template syntax** - use `{{ }}` for simple transformations
- **Pipeline when needed** - for complex cases, use the pipeline section
- **Declarative** - focus on what you want, not how to get it

### Rails Controller Actions (TOML)

Since the system currently supports Ruby, here's a realistic Rails example:

```toml
# file: extractors/rails-controllers.toml

[[rule]]
name = "rails-controller-actions"
description = "Extract Rails controller action methods"

[rule.match]
type = "definition_node"
file_pattern = "app/controllers/.*\\.rb"
definition_type = "Class"
parent_class = "ApplicationController"

[rule.create]
type = "custom_node"
label = "CONTROLLER"
properties = {
  controller_name = "{{ definition_name | remove_suffix('Controller') }}",
  file_path = "{{ primary_file_path }}",
  namespace = "{{ extract_namespace() }}"
}

[[rule]]
name = "controller-action-methods"
description = "Extract public methods as controller actions"

[rule.match]
type = "definition_node"
definition_type = "Method"
parent_type = "Class"
parent_file_pattern = "app/controllers/.*\\.rb"

[rule.create]
type = "custom_node"
label = "CONTROLLER_ACTION"
properties = {
  action_name = "{{ definition_name }}",
  controller_fqn = "{{ parent_definition.fqn }}",
  http_method = "inferred",  # Could be enhanced with route analysis
  file_path = "{{ primary_file_path }}"
}

[[rule]]
name = "controller-to-action"
description = "Connect controllers to their actions"

[rule.match]
type = "definition_relationship"
relationship_type = "CLASS_TO_METHOD"
from_file_pattern = "app/controllers/.*\\.rb"

[rule.create]
type = "custom_relationship"
from = { find_definition = "{{ from_definition_fqn }}" }
to = { find_definition = "{{ to_definition_fqn }}" }
label = "HAS_ACTION"
when = "to_definition.definition_type == 'Method'"
```

### Future Direction: Multi-Language Support

*Note: The Next.js examples shown earlier represent the future vision when TypeScript/JavaScript support is added to `parser-core`. Currently, only Ruby is supported.*

When multi-language support is available, extractors would work similarly:

```toml
# file: extractors/nextjs-routes.toml (Future)
# This would require TypeScript/JavaScript support in parser-core

[[rule]]
name = "nextjs-api-routes"
description = "Extract Next.js API route endpoints"

[rule.match]
type = "export_declaration"
file_pattern = "app/api/.*/route\\.(ts|js)"
export_name = ["GET", "POST", "PUT", "DELETE", "PATCH"]

[rule.create]
type = "custom_node"
label = "API_ENDPOINT"
properties = {
  method = "{{ export_name }}",
  route_path = "{{ file_path | extract_nextjs_route_path }}",
  file_path = "{{ file_path }}"
}
```

### Complex Ruby Analysis (GEL)

For more complex scenarios, like analyzing Ruby service patterns:

```gel
extractor "rails-service-patterns" {
  rule "service-to-model-analysis" {
    match definition_node
      where file_path matches "app/services/.*\\.rb"
      where definition_type equals "Class"
    
    create {
      service_class: DefinitionNode = current_definition()
      
      # Find all method definitions in the service
      service_methods: List[DefinitionNode] = get_definition_children(service_class)
        | filter(fn(def: DefinitionNode) -> Bool {
            get_ruby_definition_type(def) | equals("Method")
          })
      
      # Analyze which models this service works with
      # (This would require additional parser-core features for call analysis)
      related_models: List[DefinitionNode] = service_class
        | get_file_from_definition()
        | extract_referenced_classes()
        | filter(is_model_class)
      
      # Create service-to-model relationships
      service_relationships: List[CustomRelationship] = related_models
        | map(create_custom_relationship(
            from: service_class,
            to: $,
            label: "OPERATES_ON_MODEL"
          ))
      
      # Create custom service node with metadata
      service_node: CustomNode = create_custom_node(
        label: "SERVICE_CLASS",
        properties: {
          "service_name": service_class.name,
          "namespace": extract_ruby_namespace(service_class.fqn),
          "method_count": service_methods | count(),
          "file_path": service_class.primary_file_path
        }
      )
    }
  }
}

# Helper functions using actual available types
fn get_file_from_definition(def: DefinitionNode) -> FileNode {
  find_file(def.primary_file_path) | unwrap()
}

fn is_model_class(def: DefinitionNode) -> Bool {
  def.file_locations
    | map(fn(loc: DefinitionLocation) -> String { loc.file_path })
    | any(fn(path: String) -> Bool { path | matches("app/models/.*\\.rb") })
}

fn extract_referenced_classes(file: FileNode) -> List[DefinitionNode] {
  # This would require enhanced parser-core features to analyze
  # class references within file content
  find_definitions_in_file(file)
    | filter(fn(def: DefinitionNode) -> Bool {
        get_ruby_definition_type(def) | equals("Class")
      })
}
```

### Built-in Resolvers for Next.js

The system would provide these built-in resolvers:

```toml
# Built-in transformations for Next.js conventions
# These are implemented in Rust for performance

# Transform file path to Next.js route path
# app/api/users/[id]/route.ts -> /api/users/[id]
nextjs_route_path = "built-in transformer"

# Transform file path to Next.js page path  
# pages/users/[id].tsx -> /users/[id]
nextjs_page_path = "built-in transformer"

# Transform pages/api path to API route
# pages/api/users/[id].ts -> /api/users/[id]
nextjs_api_path = "built-in transformer"

# Find the containing export (GET, POST, etc.)
find_containing_export = "built-in resolver"

# Resolve call target across imports
find_function = "built-in resolver"

# Find database model from Prisma/etc
find_model = "built-in resolver"
```

This approach makes it trivial to extract Next.js routes and connect them to the broader application graph, whether you're using simple TOML rules or more complex GEL logic for advanced data flow analysis.

## Imperative Extractors (GEL)

For maximum flexibility, the system supports the **Graph Extractor Language (GEL)**, a functional, pipeline-based DSL for complex rule logic.

### Design Principles

GEL is designed around these core principles:

1. **Pipeline-based**: Operations flow through pipes like shell commands
2. **Functional**: No mutable state, operations return new values
3. **Type-safe**: All operations are explicitly typed
4. **Declarative**: Express what you want, not how to get it

### Creating Chained (Graph-Like) Relationships

This example connects a Rails controller action directly to the partial views it renders, bypassing the main view template:

```gel
extractor "rails-view-partials" {
  rule "controller-renders-partial" {
    # Type-safe pattern matching
    match call_expression 
      where file_path matches "app/controllers/.*\\.rb"
      where method_name equals "render"
    
    # Pipeline-based data flow
    create {
      # Start with the controller action
      controller_action: Definition = context_definition()
      
      # Build view path using typed operations
      view_name: String = call_arguments() | first() | extract_value()
      controller_name: String = controller_action 
        | parent_definition() 
        | definition_name() 
        | remove_suffix("Controller") 
        | to_lowercase()
      
      view_path: String = format("app/views/{}/{}.html.erb", controller_name, view_name)
      
      # Find and process partials using functional combinators
      partials: List[File] = find_file(view_path)
        | find_call_expressions(method_name: "render")
        | map(extract_partial_name)
        | map(build_partial_path(controller_name))
        | map(find_file)
        | filter(exists)
      
      # Create relationships using typed operations
      relationships: List[Relationship] = partials
        | map(create_relationship(
            from: controller_action,
            to: $,
            label: "RENDERS_PARTIAL"
          ))
    }
  }
}

# Helper function definitions (typed)
fn extract_partial_name(call: CallExpression) -> String {
  call | call_arguments() | first() | extract_value()
}

fn build_partial_path(controller_name: String) -> String -> String {
  fn(partial_name: String) -> String {
    format("app/views/{}/_{}.html.erb", controller_name, partial_name)
  }
}
```

### Simplified Syntax Features

#### 1. Pipeline Operations
Instead of complex object access, use pipeline operations:

```gel
# Old complex syntax
let partial_path = "app/views/" + controller_name + "/_" + partial_name + ".html.erb"

# New pipeline syntax
partial_path: String = format("app/views/{}/_{}.html.erb", controller_name, partial_name)
```

#### 2. Typed Variables
All variables have explicit types:

```gel
controller_action: Definition = context_definition()
view_files: List[File] = find_files(pattern: "*.html.erb")
has_partials: Bool = view_files | count() | greater_than(0)
```

#### 3. Functional Combinators
Use functional operations instead of loops:

```gel
# Instead of imperative loops
for each partial_call in partial_renders {
  let partial_name = partial_call.arguments[0].value
  # ... complex logic
}

# Use functional combinators
partial_names: List[String] = partial_renders
  | map(extract_argument(0))
  | map(extract_value)
  | filter(not_empty)
```

#### 4. Pattern Matching
Declarative pattern matching instead of conditionals:

```gel
# Instead of complex if statements
match file_extension(current_file) {
  ".rb" => ruby_specific_processing(),
  ".js" => javascript_processing(),
  ".ts" => typescript_processing(),
  _ => default_processing()
}
```

### Core Type System

GEL uses a type system based on the actual data structures from the indexing system:

```gel
# Primitive types
name: String = "example"
count: Int = 42
active: Bool = true
score: Float = 3.14

# Collection types
files: List[FileNode] = find_files(pattern: "*.rb")
definitions: List[DefinitionNode] = find_definitions(type: "Class")
mapping: Map[String, Int] = {"key": 1, "other": 2}

# Graph types from indexer
file_node: FileNode = find_file(path: "app/models/user.rb")
definition_node: DefinitionNode = find_definition(fqn: "User")
directory_node: DirectoryNode = find_directory(path: "app/models")

# Ruby-specific types from parser-core
definition_type: RubyDefinitionType = "Class"
ruby_fqn: RubyFqn = parse_fqn("Authentication::User")

# Analysis types
definition_location: DefinitionLocation = definition_node.primary_location()
graph_data: GraphData = current_analysis()

# Optional types
maybe_file: Option[FileNode] = find_file(path: "missing.rb")
maybe_definition: Option[DefinitionNode] = find_definition(fqn: "Unknown")
```

### Built-in Functions

GEL provides built-in functions based on the actual indexing system capabilities:

```gel
# File system operations
find_file(path: String) -> Option[FileNode]
find_files(pattern: String) -> List[FileNode]
find_directory(path: String) -> Option[DirectoryNode]
get_file_extension(file: FileNode) -> String
get_file_language(file: FileNode) -> String

# Definition analysis
find_definition(fqn: String) -> Option[DefinitionNode]
find_definitions(type: RubyDefinitionType) -> List[DefinitionNode]
find_definitions_in_file(file: FileNode) -> List[DefinitionNode]
get_definition_locations(def: DefinitionNode) -> List[DefinitionLocation]
get_parent_definition(def: DefinitionNode) -> Option[DefinitionNode]

# Relationship queries  
get_file_definitions(file: FileNode) -> List[DefinitionNode]
get_definition_children(def: DefinitionNode) -> List[DefinitionNode]
get_definition_relationships(def: DefinitionNode) -> List[DefinitionRelationship]

# Ruby-specific operations
parse_ruby_fqn(fqn_string: String) -> RubyFqn
extract_ruby_namespace(fqn: RubyFqn) -> List[String]
get_ruby_definition_type(def: DefinitionNode) -> RubyDefinitionType

# String operations
format(template: String, ...args) -> String
remove_suffix(text: String, suffix: String) -> String
to_lowercase(text: String) -> String
singularize(text: String) -> String
capitalize(text: String) -> String

# List operations
map(list: List[T], fn: T -> U) -> List[U]
filter(list: List[T], fn: T -> Bool) -> List[T]
first(list: List[T]) -> Option[T]
count(list: List[T]) -> Int

# Custom graph operations
create_custom_relationship(from: DefinitionNode, to: DefinitionNode, label: String) -> CustomRelationship
create_custom_node(label: String, properties: Map[String, Any]) -> CustomNode
```

### ActiveRecord Example in New GEL

Here's how the ActiveRecord association example looks using the actual available types:

```gel
extractor "activerecord-associations" {
  rule "has-many-association" {
    match definition_node
      where file_path matches "app/models/.*\\.rb"
      where definition_type equals "Class"
      where contains_ruby_pattern("has_many")
    
    create {
      source_model: DefinitionNode = current_definition()
      
      # Extract association patterns from the Ruby definition
      association_calls: List[String] = source_model
        | extract_ruby_method_calls("has_many")
        | map(get_first_argument)
      
      # Create relationships for each association
      relationships: List[CustomRelationship] = association_calls
        | map(build_target_model_name)
        | map(find_definition_by_name)
        | filter(is_some)
        | map(create_custom_relationship(
            from: source_model,
            to: $,
            label: "HAS_MANY"
          ))
    }
  }
}

# Helper function using actual available types
fn build_target_model_name(association: String) -> String {
  association | singularize() | capitalize()
}

fn find_definition_by_name(name: String) -> Option[DefinitionNode] {
  find_definitions(type: "Class")
    | filter(fn(def: DefinitionNode) -> Bool {
        def.name | equals(name)
      })
    | first()
}
```

This redesigned GEL language is:
- **More declarative**: Uses functional combinators instead of imperative loops
- **Type-safe**: Every operation has explicit types
- **Simpler**: No complex object syntax, just pipeline operations
- **Readable**: Clear data flow from top to bottom

## Extractor Engine Implementation

The extractor engine works as an interpreter. It parses extractor files (both TOML and GEL) into a common set of Rust data structures and executes them against the code analysis results.

### GEL Implementation Details

#### Parsing with `pest`

GEL can be formally defined with a Parsing Expression Grammar (PEG), which is ideal for a tool like `pest`.

```rust
// File: gel.pest
WHITESPACE = _{ " " | "\t" | "\r" | "\n" }
COMMENT    = _{ "#" ~ (!"\n" ~ ANY)* }

// Basic tokens
ident = @{ (ASCII_ALPHA | "_") ~ (ASCII_ALPHANUMERIC | "_")* }
string = @{ "\"" ~ (esc | !"\"")* ~ "\"" }
esc    =  { "\\" ~ ANY }
number = @{ "-"? ~ ASCII_DIGIT+ }
boolean = @{ "true" | "false" }
literal = { string | number | boolean | "null" }

// Type system
primitive_type = { "String" | "Int" | "Bool" | "Float" }
indexer_type = { "FileNode" | "DirectoryNode" | "DefinitionNode" | "DefinitionLocation" | "GraphData" }
ruby_type = { "RubyDefinitionType" | "RubyFqn" | "RubyDefinitionInfo" }
relationship_type = { "CustomRelationship" | "CustomNode" | "DefinitionRelationship" | "FileDefinitionRelationship" }
graph_type = { indexer_type | ruby_type | relationship_type }
collection_type = { "List" ~ "[" ~ type_expr ~ "]" | "Map" ~ "[" ~ type_expr ~ "," ~ type_expr ~ "]" }
option_type = { "Option" ~ "[" ~ type_expr ~ "]" }
type_expr = { primitive_type | graph_type | collection_type | option_type }

// Parameters and arguments
param = { ident ~ ":" ~ type_expr }
param_list = { param ~ ("," ~ param)* }
arg_list = { expression ~ ("," ~ expression)* }

// Expressions (forward declaration resolved)
primary_expr = { 
    literal | 
    function_call | 
    variable_ref | 
    lambda_expr | 
    "(" ~ expression ~ ")"
}

variable_ref = { ident | "$" }
function_call = { ident ~ "(" ~ arg_list? ~ ")" }

lambda_expr = { "fn" ~ "(" ~ param_list? ~ ")" ~ "->" ~ type_expr ~ "{" ~ expression ~ "}" }

pipeline_step = { ident ~ "(" ~ arg_list? ~ ")" }
pipeline_expr = { primary_expr ~ ("|" ~ pipeline_step)* }

match_arm = { pattern ~ "=>" ~ expression }
match_expr = { "match" ~ expression ~ "{" ~ match_arm* ~ "}" }
pattern = { literal | "_" }

expression = { pipeline_expr | match_expr }

// Statements
typed_let_statement = { ident ~ ":" ~ type_expr ~ "=" ~ expression }
create_statement = { "create" ~ "{" ~ statement* ~ "}" }
statement = { typed_let_statement | create_statement }

// Match conditions
condition_op = { "matches" | "equals" | "greater_than" | "less_than" }
where_clause = { "where" ~ ident ~ condition_op ~ expression }
match_block = { "match" ~ ident ~ where_clause* }

// Top-level constructs
function_def = { "fn" ~ ident ~ "(" ~ param_list? ~ ")" ~ "->" ~ type_expr ~ "{" ~ expression ~ "}" }
rule = { "rule" ~ string ~ "{" ~ match_block ~ create_statement ~ "}" }
extractor = { "extractor" ~ string ~ "{" ~ rule+ ~ function_def* ~ "}" }
file = { SOI ~ extractor+ ~ EOI }
```

#### Rust AST Structures

The `pest` grammar is parsed into a set of Rust structs that represent the language's AST.

```rust
pub struct Extractor {
    pub name: String,
    pub rules: Vec<Rule>,
    pub functions: Vec<FunctionDef>,
}

pub struct Rule {
    pub name: String,
    pub match_block: MatchBlock,
    pub create_block: CreateBlock,
}

pub struct MatchBlock {
    pub target_type: String,
    pub conditions: Vec<WhereClause>,
}

pub struct WhereClause {
    pub field: String,
    pub operator: ConditionOp,
    pub value: Expression,
}

pub enum ConditionOp {
    Matches,
    Equals,
    GreaterThan,
    LessThan,
}

pub struct CreateBlock {
    pub statements: Vec<Statement>,
}

pub struct FunctionDef {
    pub name: String,
    pub params: Vec<Parameter>,
    pub return_type: TypeExpr,
    pub body: Expression,
}

pub struct Parameter {
    pub name: String,
    pub type_expr: TypeExpr,
}

pub enum TypeExpr {
    Primitive(PrimitiveType),
    List(Box<TypeExpr>),
    Map(Box<TypeExpr>, Box<TypeExpr>),
    Option(Box<TypeExpr>),
    Graph(GraphType),
}

pub enum PrimitiveType {
    String,
    Int,
    Bool,
    Float,
}

pub enum IndexerType {
    FileNode,
    DirectoryNode,
    DefinitionNode,
    DefinitionLocation,
    GraphData,
}

pub enum RubyType {
    RubyDefinitionType,
    RubyFqn,
    RubyDefinitionInfo,
}

pub enum RelationshipType {
    CustomRelationship,
    CustomNode,
    DefinitionRelationship,
    FileDefinitionRelationship,
}

pub enum GraphType {
    Indexer(IndexerType),
    Ruby(RubyType),
    Relationship(RelationshipType),
}

pub enum Statement {
    TypedLet { 
        variable_name: String, 
        type_expr: TypeExpr, 
        value: Expression 
    },
    Create { 
        statements: Vec<Statement> 
    },
}

pub enum Expression {
    Pipeline(PipelineExpr),
    Match(MatchExpr),
    Literal(Value),
    FunctionCall { name: String, args: Vec<Expression> },
    VariableRef(String),
    Lambda(LambdaExpr),
}

pub struct PipelineExpr {
    pub start: Box<Expression>,
    pub steps: Vec<PipelineStep>,
}

pub enum PipelineStep {
    FunctionCall { name: String, args: Vec<Expression> },
    MethodCall { name: String, args: Vec<Expression> },
}

pub struct MatchExpr {
    pub target: Box<Expression>,
    pub arms: Vec<MatchArm>,
}

pub struct MatchArm {
    pub pattern: Pattern,
    pub expression: Expression,
}

pub enum Pattern {
    Literal(Value),
    Wildcard,
}

pub struct LambdaExpr {
    pub params: Vec<Parameter>,
    pub return_type: TypeExpr,
    pub body: Box<Expression>,
}

#[derive(Debug, Clone)]
pub enum Value {
    String(String),
    Int(i64),
    Bool(bool),
    Float(f64),
    Node(GraphNode),
    List(Vec<Value>),
    Map(HashMap<String, Value>),
    Null,
}
```

#### Interpreter Logic

An `ExtractorRunner` iterates through code elements and executes the parsed rules using a `TypedExecutionContext`.

```rust
struct TypedExecutionContext<'a> {
    project_analysis: &'a ProjectAnalysis,
    current_node: &'a GraphNode,
    variables: std::collections::HashMap<String, TypedValue>,
    functions: &'a HashMap<String, FunctionDef>,
}

struct TypedValue {
    value: Value,
    type_expr: TypeExpr,
}

impl<'a> TypedExecutionContext<'a> {
    fn evaluate_expression(&self, expr: &Expression) -> Result<TypedValue, ExecutionError> {
        match expr {
            Expression::Literal(value) => Ok(TypedValue {
                value: value.clone(),
                type_expr: self.infer_type(value),
            }),
            Expression::Pipeline(pipeline) => self.evaluate_pipeline(pipeline),
            Expression::Match(match_expr) => self.evaluate_match(match_expr),
            Expression::FunctionCall { name, args } => self.call_function(name, args),
            Expression::VariableRef(name) => self.get_variable(name),
            Expression::Lambda(lambda) => self.create_lambda(lambda),
        }
    }

    fn evaluate_pipeline(&self, pipeline: &PipelineExpr) -> Result<TypedValue, ExecutionError> {
        let mut current_value = self.evaluate_expression(&pipeline.start)?;
        
        for step in &pipeline.steps {
            current_value = match step {
                PipelineStep::FunctionCall { name, args } => {
                    let mut all_args = vec![current_value];
                    for arg in args {
                        all_args.push(self.evaluate_expression(arg)?);
                    }
                    self.call_function_with_args(name, all_args)?
                }
                PipelineStep::MethodCall { name, args } => {
                    self.call_method(&current_value, name, args)?
                }
            };
        }
        
        Ok(current_value)
    }

    fn execute_statement(&mut self, stmt: &Statement) -> Result<(), ExecutionError> {
        match stmt {
            Statement::TypedLet { variable_name, type_expr, value } => {
                let evaluated_value = self.evaluate_expression(value)?;
                
                // Type checking
                if !self.type_matches(&evaluated_value.type_expr, type_expr) {
                    return Err(ExecutionError::TypeMismatch {
                        expected: type_expr.clone(),
                        actual: evaluated_value.type_expr,
                    });
                }
                
                self.variables.insert(variable_name.clone(), evaluated_value);
                Ok(())
            }
            Statement::Create { statements } => {
                for statement in statements {
                    self.execute_statement(statement)?;
                }
                Ok(())
            }
        }
    }

    fn call_function(&self, name: &str, args: &[Expression]) -> Result<TypedValue, ExecutionError> {
        match name {
            "find_file" => self.builtin_find_file(args),
            "find_files" => self.builtin_find_files(args),
            "find_definition" => self.builtin_find_definition(args),
            "context_definition" => self.builtin_context_definition(),
            "format" => self.builtin_format(args),
            "map" => self.builtin_map(args),
            "filter" => self.builtin_filter(args),
            "create_relationship" => self.builtin_create_relationship(args),
            _ => {
                // Check for user-defined functions
                if let Some(func_def) = self.functions.get(name) {
                    self.call_user_function(func_def, args)
                } else {
                    Err(ExecutionError::UnknownFunction(name.to_string()))
                }
            }
        }
    }

    fn type_matches(&self, actual: &TypeExpr, expected: &TypeExpr) -> bool {
        match (actual, expected) {
            (TypeExpr::Primitive(a), TypeExpr::Primitive(b)) => a == b,
            (TypeExpr::List(a), TypeExpr::List(b)) => self.type_matches(a, b),
            (TypeExpr::Option(a), TypeExpr::Option(b)) => self.type_matches(a, b),
            (TypeExpr::Graph(a), TypeExpr::Graph(b)) => a == b,
            // Allow Option[T] to match T (for convenience)
            (TypeExpr::Option(inner), expected) => self.type_matches(inner, expected),
            _ => false,
        }
    }
}

#[derive(Debug)]
enum ExecutionError {
    TypeMismatch { expected: TypeExpr, actual: TypeExpr },
    UnknownFunction(String),
    UnknownVariable(String),
    ArgumentCount { expected: usize, actual: usize },
    InvalidArgument(String),
}
```

### TOML Implementation Details

The TOML-based extractor is the simpler front-end to the same engine. The runner parses the TOML files into the same underlying Rust `Rule` and `Statement` structures, which are then executed by the same interpreter logic. This reuses the core engine while providing a simpler, declarative interface.

## Core Implementation Plan

The implementation will integrate with the existing indexer architecture, leveraging the current `GraphData` structure and analysis pipeline.

### `indexer` Crate Changes

**New `analysis::extractors` module:**
```rust
// New module structure
pub mod extractors {
    pub mod engine;     // TOML/GEL parsing and execution
    pub mod toml;       // TOML extractor implementation  
    pub mod gel;        // GEL language implementation
    pub mod builtin;    // Built-in functions and resolvers
    pub mod types;      // Custom node/relationship types
}
```

**Integration Points:**
- **`AnalysisService::analyze_results()`** - Add extractor execution after standard analysis
- **`GraphData`** - Extend with `custom_nodes: Vec<CustomNode>` and `custom_relationships: Vec<CustomRelationship>`
- **`FileProcessingResult`** - Remains unchanged, extractors work with existing analysis results

**Key Components:**
- **`ExtractorEngine`** - Loads and executes extractors from `extractors/` directory
- **`ExtractorContext`** - Provides access to current `GraphData`, `DefinitionNode`s, `FileNode`s, etc.
- **`CustomExtractorResult`** - Output structure containing new nodes and relationships

### `database` Crate Changes

**Dynamic Schema Management:**
- **`SchemaManager`** - Detect custom node/relationship types in `GraphData` and create corresponding Kuzu tables
- **`WriterService`** - Handle writing custom nodes and relationships to dynamically created Parquet files
- **Schema Versioning** - Track custom schema changes across indexing runs

### Integration with Current System

**Phase 1 - TOML Extractors:**
1. Add `ExtractorEngine` to `AnalysisService` 
2. Execute extractors after Ruby analysis completes
3. Merge custom results into existing `GraphData`
4. Extend writer/schema to handle custom types

**Phase 2 - GEL Language:**
1. Implement GEL parser using `pest`
2. Add GEL interpreter with type checking
3. Provide rich built-in function library

**No Breaking Changes:**
- Existing analysis pipeline remains unchanged
- Current node/relationship types are preserved
- Extractors are purely additive to the graph

### Current Limitations and Scope

**Language Support:**
- Currently only Ruby is fully supported by `parser-core`
- Future language support requires extending `parser-core` first
- Extractors operate on structured analysis results, not raw AST

**Available Data:**
- **Structured Analysis**: `DefinitionNode`, `FileNode`, `DirectoryNode` with metadata
- **Ruby-Specific**: `RubyDefinitionType`, `RubyFqn`, definition relationships
- **No AST Access**: Extractors don't have direct access to syntax trees (by design)
- **No Raw Code Patterns**: Complex code pattern matching requires extending Ruby analyzer

**Built-in Capabilities:**
- File system traversal and metadata
- Definition lookup by FQN, type, file
- Existing relationship queries
- Ruby namespace and type analysis

**Future Extensions Needed:**
- Multi-language support requires `parser-core` updates
- Advanced code pattern matching needs analyzer extensions
- Call graph analysis requires additional parser-core features

## Future Work

*   **Advanced Query Language for Extractors:** We could create a more advanced query language for extractors, allowing developers to define more complex capture patterns.
*   **UI for Managing Extractors:** We could create a UI for managing extractors, allowing developers to enable, disable, and configure extractors without editing YAML files.
*   **Pre-built Extractor Library:** We could create a library of pre-built extractors for popular languages and frameworks.
