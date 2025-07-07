# Design Doc: Extensible Extractor System for the Knowledge Graph

## Motivation

The Knowledge Graph is a powerful tool for understanding and analyzing codebases. However, its current capabilities are limited to the languages and frameworks that are explicitly supported by the core indexing pipeline. To unlock the full potential of the Knowledge Graph, we need to enable developers to extend it with their own custom knowledge.

This document outlines a plan for creating an extensible extractor system that will allow developers to define custom node and relationship types, enabling them to integrate their own language- or framework-specific knowledge into the graph. This will empower teams like GitLab Security to implement their own security-focused extractors, and will allow open-source developers to contribute extractors for their favorite frameworks.

## Goals and Non-Goals

### Goals

*   Create a flexible and extensible system for defining custom graph nodes and relationships.
*   Enable developers to create custom extractors using either YAML configuration files or lightweight Rust code.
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

## Graph Extractor Language (GEL)

The core of the extensible extractor system will be a new Domain-Specific Language (DSL) for defining custom extractors, called the **Graph Extractor Language (GEL)**. GEL is a rule-based language that is designed to be easy to learn and use, while still being powerful enough to express complex extraction logic.

### Syntax

The basic building block of a GEL extractor is a `rule`. A rule consists of a `match` block and a `create` block. The `match` block specifies a set of conditions that must be met for the rule to be triggered. The `create` block specifies the custom nodes and relationships that will be created when the rule is triggered.

Here's an example of a GEL extractor for Next.js routes:

```gel
extractor "nextjs-routes" {
  rule "http-get-route" {
    match {
      file.path ends_with "route.ts"
      definition.name == "GET"
    }
    create {
      node HttpRoute {
        name: file.path,
        method: "GET"
      }
      relationship (HttpRoute)-[DEFINED_IN]->(file)
    }
  }

  rule "http-post-route" {
    match {
      file.path ends_with "route.ts"
      definition.name == "POST"
    }
    create {
      node HttpRoute {
        name: file.path,
        method: "POST"
      }
      relationship (HttpRoute)-[DEFINED_IN]->(file)
    }
  }
}
```

This extractor defines two rules: `http-get-route` and `http-post-route`. The `http-get-route` rule will be triggered for any file whose path ends with `route.ts` and that contains a definition named "GET". When the rule is triggered, it will create a new `HttpRoute` node and a `DEFINED_IN` relationship between the new node and the file.

### Intellisense and Tooling

GEL is designed with intellisense and tooling in mind. The language has a simple and regular syntax that can be easily parsed by a language server. This will allow us to provide features like:

*   **Syntax highlighting:** GEL code will be highlighted in the editor to make it easier to read and understand.
*   **Code completion:** The editor will provide suggestions for keywords, functions, and properties as the user types.
*   **Error checking:** The editor will check for errors in the GEL code and provide real-time feedback to the user.
*   **Documentation on hover:** The editor will display documentation for keywords, functions, and properties when the user hovers over them.

## Implementation Details

The implementation of the extensible extractor system will require changes to the `indexer` and `database` crates.

### `indexer` Crate

*   **`analysis::custom` module:** A new `custom` module will be created in the `analysis` crate to house the new extensibility features. This module will contain the `Extractor` trait, the `CustomNode` and `CustomRelationship` structs, and the `CustomExtractor` struct.
*   **`ExtractorRunner`:** A new `ExtractorRunner` struct will be created in the `analysis::custom` module. This struct will be responsible for discovering, loading, and executing custom extractors.
*   **`AnalysisService`:** The `AnalysisService` will be updated to include an `ExtractorRunner`. The `analyze_results` method will be modified to execute the custom extractors and incorporate the resulting custom nodes and relationships into the `GraphData` struct.
*   **`WriterService`:** The `WriterService` will be updated to handle the new custom node and relationship types. It will dynamically create Parquet files for each custom node and relationship type.

### `database` Crate

*   **`SchemaManager`:** The `SchemaManager` will be updated to dynamically create Kuzu tables for the new custom node and relationship types. It will inspect the `GraphData` struct to determine which custom node and relationship types need to be created.

## Use Cases and Examples

The primary power of the extensible extractor system is its ability to codify framework-specific knowledge into the graph. This allows developers to create high-level representations of their application’s architecture, making it easier to understand and analyze.

GEL operates on the rich, structured data provided by the `gitlab-code-parser`, not on raw source code. This means extractors work with high-level concepts like `definitions`, `call_expressions`, and `imports`, which the parser has already extracted from the Abstract Syntax Tree (AST).

Below are some examples of how GEL could be used to extract knowledge from popular web frameworks.

### Ruby on Rails

Ruby on Rails relies heavily on conventions, which can be captured effectively with custom extractors by analyzing the call expressions and definitions identified by the parser.

#### ActiveRecord Model Associations

We can create an extractor to understand the relationships between ActiveRecord models (`has_many`, `belongs_to`, etc.). This allows us to build a complete entity-relationship diagram of the application directly from the code.

```gel
extractor "rails-activerecord" {
  # This rule identifies `has_many` relationships between models.
  rule "has-many-association" {
    # The `match` block iterates over all call expressions found by the parser.
    match call_expression {
      # Filter for calls within model files.
      file.path matches "app/models/.*\\.rb"
      # The parser identifies the method being called.
      call_expression.method_name == "has_many"
    }
    create {
      # `context.definition` refers to the DefinitionNode of the current
      # scope, which in this case is the model class (e.g., Article).
      let from_model = context.definition

      # The parser provides the arguments to the call expression.
      # Here, we get the first argument, which is the association name (e.g., :comments).
      let association_name = call_expression.arguments[0].value

      # To find the associated model, we need to singularize and capitalize
      # the association name (e.g., :comments -> "Comment").
      # We assume GEL provides helper functions for this.
      let to_model_name = capitalize(singularize(association_name))
      let to_model = find_definition(name: to_model_name, type: "Class")

      # If the associated model's definition is found, create a relationship.
      if to_model != null {
        relationship (from_model)-[HAS_MANY]->(to_model)
      }
    }
  }

  # A similar rule can be created for `belongs_to` associations.
  rule "belongs-to-association" {
    match call_expression {
      file.path matches "app/models/.*\\.rb"
      call_expression.method_name == "belongs_to"
    }
    create {
      let from_model = context.definition
      let association_name = call_expression.arguments[0].value
      let to_model_name = capitalize(association_name)
      let to_model = find_definition(name: to_model_name, type: "Class")

      if to_model != null {
        relationship (from_model)-[BELONGS_TO]->(to_model)
      }
    }
  }
}
```

#### Routes and Controller Actions

Another powerful use case is linking Rails routes directly to the controller actions that handle them. This provides a clear map of the application’s public API and entry points.

```gel
extractor "rails-routes" {
  rule "http-get-route" {
    match call_expression {
      file.path == "config/routes.rb"
      call_expression.method_name == "get"
    }
    create {
      # The parser provides arguments with their values and types.
      let route_path = call_expression.arguments[0].value
      let target_arg = find_argument(call_expression, name: "to") # e.g., to: 'articles#index'
      let target = target_arg.value

      # Split the target to get the controller and action names.
      let controller_class_name = capitalize(split(target, '#')[0]) + "Controller"
      let action_method_name = split(target, '#')[1]
      let method_fqn = controller_class_name + "#" + action_method_name

      # Create a new custom node for the route.
      node RailsRoute {
        path: route_path,
        http_method: "GET",
        controller: controller_class_name,
        action: action_method_name
      }

      # Find the definition of the controller action.
      let target_definition = find_definition(fqn: method_fqn)

      # Create a relationship from the route to the action.
      if target_definition != null {
        relationship (RailsRoute)-[HANDLED_BY]->(target_definition)
      }
    }
  }
  # Similar rules would be created for post, put, delete, etc.
}
```

### Django

The same principles can be applied to other frameworks, like Django for Python.

#### URL Patterns and Views

An extractor can parse `urls.py` files to link URL patterns to the view functions that handle them by inspecting call expressions to `path()`.

```gel
extractor "django-urls" {
  rule "url-pattern" {
    match call_expression {
      file.path ends_with "urls.py"
      call_expression.method_name == "path"
    }
    create {
      let route_path = call_expression.arguments[0].value
      let view_argument = call_expression.arguments[1]

      # The parser provides an FQN hint for the view function,
      # which requires resolving the `views` import.
      let view_fqn = view_argument.fqn_hint # e.g., "my_app.views.article_list"

      # Create the custom URL node.
      node DjangoUrl {
        path: route_path
      }

      # Find the view function's definition.
      let view_definition = find_definition(fqn: view_fqn)

      # Create the relationship.
      if view_definition != null {
        relationship (DjangoUrl)-[HANDLED_BY]->(view_definition)
      }
    }
  }
}
```

These examples illustrate how GEL can be used to build a rich, framework-aware knowledge graph, enabling deeper code understanding and more powerful analysis tools by leveraging the semantic data extracted by `gitlab-code-parser`.

### Creating Chained (Graph-Like) Relationships

GEL is not limited to creating simple, direct relationships. It can traverse existing connections in the graph to establish more complex, high-level links. This allows you to model multi-step architectural patterns.

A great example is connecting a Rails controller action to the partial views it renders indirectly. The chain of rendering is often `Controller Action -> Renders -> Main View Template -> Renders -> Partial Template`. We can create a direct link from the action to the partial, skipping the intermediate view.

```gel
extractor "rails-view-partials" {
  rule "controller-renders-partial" {
    # 1. Find the initial "render" call in a controller action.
    match call_expression {
      file.path matches "app/controllers/.*\\.rb"
      call_expression.method_name == "render"
    }
    create {
      # The controller action is our starting point (Node A).
      let controller_action = context.definition

      # 2. Find the main view template (Node B).
      # The parser gives us the argument to `render`, e.g., "show".
      let view_name = call_expression.arguments[0].value
      # We can construct the view's path from the controller's name.
      let controller_name = controller_action.parent.name.replace("Controller", "").lower()
      let view_path = "app/views/" + controller_name + "/" + view_name + ".html.erb"
      let view_file = find_file(path: view_path)

      # If we found the main view file, proceed.
      if view_file != null {
        # 3. Find all "render" calls inside the main view file.
        # This is the key graph traversal step. We query the analysis results of another node.
        let partial_renders = find_call_expressions(in_file: view_file, method_name: "render")

        # 4. For each partial render call, find the partial file (Node C).
        for each partial_call in partial_renders {
          let partial_name = partial_call.arguments[0].value
          let partial_path = "app/views/" + controller_name + "/_" + partial_name + ".html.erb"
          let partial_file = find_file(path: partial_path)

          # 5. Create the direct relationship from Action to Partial (A -> C).
          if partial_file != null {
            relationship (controller_action)-[RENDERS_PARTIAL]->(partial_file)
          }
        }
      }
    }
  }
}
```

This example shows how a single rule can traverse multiple nodes and relationships (`ControllerAction` -> `render` call -> `View File` -> `render` call -> `Partial File`) to create a powerful new shortcut in the graph.

### Alternative: TOML-based Extractors

For teams that prefer a standard configuration format over a custom DSL, extractors can also be defined in TOML files. This approach is more declarative and data-driven. Instead of writing imperative logic, you define structured patterns and declare the graph elements that should be created when those patterns are matched.

The extractor runner is responsible for interpreting these TOML files. It would support a set of pre-defined match conditions, queries (`find_definition`, etc.), and template functions (`capitalize`, `split`, etc.) to process the declarations.

This structured format clearly separates the match **conditions** from the **captures** (variables to be used later).

Here are the same Rails examples, implemented in a hypothetical `extractors/rails.toml` file.

#### ActiveRecord Model Associations in TOML

```toml
# file: extractors/rails.toml

[[rule]]
name = "activerecord-has-many"
# Defines what kind of code element this rule runs on.
on = "call_expression"

# A table of conditions that must all be true for the rule to trigger.
[rule.match]
"file.path" = { matches = "app/models/.*\\.rb" }
"call_expression.method_name" = { eq = "has_many" }

# A table defining variables to capture from the matched context.
[rule.captures]
ASSOC = "call_expression.arguments[0].value"

# A list of graph elements to create when the rule matches.
create = [
  {
    type = "relationship",
    from = "context.definition", # The containing class/module
    # The `to` field uses a query to find the target node.
    # The extractor runner processes the template with helper functions.
    to = {
      query = "find_definition",
      params = {
        name = "{{ capitalize(singularize(ASSOC)) }}",
        type = "Class"
      }
    },
    label = "HAS_MANY"
  }
]
```

#### Routes and Controller Actions in TOML

This example shows how multiple graph elements can be created from a single match.

```toml
[[rule]]
name = "rails-get-route"
on = "call_expression"

[rule.match]
"file.path" = { eq = "config/routes.rb" }
"call_expression.method_name" = { eq = "get" }

[rule.captures]
PATH = "call_expression.arguments[0].value"
TARGET = "find_argument(call_expression, name: 'to').value" # e.g., "articles#index"

create = [
  # Step 1: Create the custom RailsRoute node.
  {
    type = "node",
    label = "RailsRoute",
    # Use templating to construct properties from captured values.
    properties = {
      path = "{{ PATH }}",
      http_method = "GET",
      controller = "{{ capitalize(split(TARGET, '#')[0]) }}Controller",
      action = "{{ split(TARGET, '#')[1] }}"
    },
    # Assign the new node a temporary ID for use in the next step.
    id = "new_route"
  },
  # Step 2: Create the relationship from the new node to the controller action.
  {
    type = "relationship",
    from = "new_route", # Reference the node created in the previous step.
    to = {
      query = "find_definition",
      params = {
        fqn = "{{ capitalize(split(TARGET, '#')[0]) }}Controller#{{ split(TARGET, '#')[1] }}"
      }
    },
    label = "HANDLED_BY"
  }
]
```

### Connecting Nodes Across Files (TOML)

This more complex example shows how a declarative pipeline in TOML can handle cross-file relationship creation.

```toml
# file: extractors/rails-services.toml

[[rule]]
name = "callback-triggers-service"
on = "call_expression"

# Step 1: Find the initial `after_create` callback in a model.
[rule.match]
"file.path" = { matches = "app/models/.*\\.rb" }
"call_expression.method_name" = { eq = "after_create" }

[rule.captures]
source_model = "context.definition"
callback_name = "call_expression.arguments[0].value"

# Step 2: Define a sequence of chained actions to perform after the match.
# This declarative pipeline finds the service and creates the final relationship.
actions = [
  # Find the definition of the callback method itself.
  {
    type = "query",
    query = "find_definition",
    params = { name = "{{ callback_name }}", in_definition = "{{ source_model }}" },
    # Store the result in a new variable named `callback_method`.
    id = "callback_method"
  },
  # Find all method calls *inside* the callback method we just found.
  {
    type = "query",
    query = "find_call_expressions",
    params = { in_definition = "{{ callback_method }}" },
    # This query returns a list; the runner will iterate over it for subsequent actions.
    id = "service_calls",
    iterate = true
  },
  # For each call found in the previous step, find the service definition.
  # This is the key cross-file step.
  {
    type = "query",
    query = "find_definition",
    # `service_calls.item` refers to the current item in the iteration.
    # The parser provides the FQN hint for the receiver of the call.
    params = { fqn = "{{ service_calls.item.receiver_fqn }}" },
    id = "service_definition"
  },
  # Finally, create the relationship if the service was found.
  {
    type = "create",
    # Add a condition to ensure we only link to actual services.
    when = "service_definition.path matches 'app/services/.*'",
    elements = [
      {
        type = "relationship",
        from = "{{ source_model }}",
        to = "{{ service_definition }}",
        label = "TRIGGERS_SERVICE"
      }
    ]
  }
]
```

## Future Work

*   **Advanced Query Language for Extractors:** We could create a more advanced query language for extractors, allowing developers to define more complex capture patterns.
*   **UI for Managing Extractors:** We could create a UI for managing extractors, allowing developers to enable, disable, and configure extractors without editing YAML files.
*   **Pre-built Extractor Library:** We could create a library of pre-built extractors for popular languages and frameworks.
