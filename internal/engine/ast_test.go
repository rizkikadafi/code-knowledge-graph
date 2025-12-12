package engine

import (
	"testing"
)

func TestBuildAST_SimpleTraversal(t *testing.T) {
	query := `{
		"query_type": "traversal",
		"nodes": [
			{
				"id": "i",
				"label": "Issue",
				"filters": {
					"state": "opened"
				}
			},
			{
				"id": "p",
				"label": "Project"
			}
		],
		"relationships": [
			{
				"type": "ISSUE_IN_PROJECT",
				"from": "i",
				"to": "p"
			}
		],
		"limit": 25,
		"order_by": {
			"node": "i",
			"property": "created_at",
			"direction": "DESC"
		}
	}`

	ast, err := BuildAST(query)
	if err != nil {
		t.Fatalf("BuildAST failed: %v", err)
	}

	// Verify query type
	if ast.QueryType != QueryTypeTraversal {
		t.Errorf("expected query_type=%q, got %q", QueryTypeTraversal, ast.QueryType)
	}

	// Verify limit
	if ast.Limit != 25 {
		t.Errorf("expected limit=25, got %d", ast.Limit)
	}

	// Verify nodes
	if len(ast.Nodes) != 2 {
		t.Fatalf("expected 2 nodes, got %d", len(ast.Nodes))
	}

	// Verify first node
	if ast.Nodes[0].ID != "i" {
		t.Errorf("expected node[0].id=%q, got %q", "i", ast.Nodes[0].ID)
	}
	if ast.Nodes[0].Label != NodeLabelIssue {
		t.Errorf("expected node[0].label=%q, got %q", NodeLabelIssue, ast.Nodes[0].Label)
	}
	if filter, ok := ast.Nodes[0].Filters["state"]; !ok {
		t.Error("expected filter 'state' to exist")
	} else if !filter.IsSimple || filter.Value != "opened" {
		t.Errorf("expected simple filter with value='opened', got IsSimple=%v, Value=%v", filter.IsSimple, filter.Value)
	}

	// Verify relationships
	if len(ast.Relationships) != 1 {
		t.Fatalf("expected 1 relationship, got %d", len(ast.Relationships))
	}
	rel := ast.Relationships[0]
	if len(rel.Types) != 1 || rel.Types[0] != RelTypeIssueInProject {
		t.Errorf("expected relationship type=%q, got %v", RelTypeIssueInProject, rel.Types)
	}
	if rel.From != "i" || rel.To != "p" {
		t.Errorf("expected from=i, to=p, got from=%s, to=%s", rel.From, rel.To)
	}

	// Verify order_by
	if ast.OrderBy == nil {
		t.Fatal("expected order_by to be set")
	}
	if ast.OrderBy.Node != "i" || ast.OrderBy.Property != "created_at" || ast.OrderBy.Direction != OrderDirectionDESC {
		t.Errorf("unexpected order_by: %+v", ast.OrderBy)
	}

	// Print visualization
	t.Logf("AST visualization:\n%s", ast.Visualize())
}

func TestBuildAST_Aggregation(t *testing.T) {
	query := `{
		"query_type": "aggregation",
		"nodes": [
			{ "id": "i", "label": "Issue" },
			{ "id": "p", "label": "Project" }
		],
		"relationships": [
			{
				"type": "ISSUE_IN_PROJECT",
				"from": "i",
				"to": "p"
			}
		],
		"aggregations": [
			{
				"function": "count",
				"target": "i",
				"group_by": "p",
				"alias": "issue_count"
			}
		],
		"aggregation_sort": {
			"agg_index": 0,
			"direction": "DESC"
		},
		"limit": 10
	}`

	ast, err := BuildAST(query)
	if err != nil {
		t.Fatalf("BuildAST failed: %v", err)
	}

	if ast.QueryType != QueryTypeAggregation {
		t.Errorf("expected query_type=%q, got %q", QueryTypeAggregation, ast.QueryType)
	}

	// Verify aggregations
	if len(ast.Aggregations) != 1 {
		t.Fatalf("expected 1 aggregation, got %d", len(ast.Aggregations))
	}
	agg := ast.Aggregations[0]
	if agg.Function != AggFunctionCount {
		t.Errorf("expected function=count, got %s", agg.Function)
	}
	if agg.Target != "i" || agg.GroupBy != "p" || agg.Alias != "issue_count" {
		t.Errorf("unexpected aggregation: %+v", agg)
	}

	// Verify aggregation_sort
	if ast.AggregationSort == nil {
		t.Fatal("expected aggregation_sort to be set")
	}
	if ast.AggregationSort.AggIndex != 0 || ast.AggregationSort.Direction != OrderDirectionDESC {
		t.Errorf("unexpected aggregation_sort: %+v", ast.AggregationSort)
	}

	t.Logf("AST visualization:\n%s", ast.Visualize())
}

func TestBuildAST_PathFinding(t *testing.T) {
	query := `{
		"query_type": "path_finding",
		"nodes": [
			{ "id": "start", "label": "Issue", "node_ids": [100] },
			{ "id": "end", "label": "Issue", "node_ids": [200] }
		],
		"relationships": [],
		"path": {
			"type": "shortest",
			"from": "start",
			"to": "end",
			"max_depth": 3
		}
	}`

	ast, err := BuildAST(query)
	if err != nil {
		t.Fatalf("BuildAST failed: %v", err)
	}

	if ast.QueryType != QueryTypePathFinding {
		t.Errorf("expected query_type=%q, got %q", QueryTypePathFinding, ast.QueryType)
	}

	// Verify nodes with node_ids
	if len(ast.Nodes[0].NodeIDs) != 1 || ast.Nodes[0].NodeIDs[0] != 100 {
		t.Errorf("expected node_ids=[100], got %v", ast.Nodes[0].NodeIDs)
	}

	// Verify path config
	if ast.Path == nil {
		t.Fatal("expected path to be set")
	}
	if ast.Path.Type != PathTypeShortest {
		t.Errorf("expected path.type=shortest, got %s", ast.Path.Type)
	}
	if ast.Path.From != "start" || ast.Path.To != "end" {
		t.Errorf("expected from=start, to=end, got from=%s, to=%s", ast.Path.From, ast.Path.To)
	}
	if ast.Path.MaxDepth != 3 {
		t.Errorf("expected max_depth=3, got %d", ast.Path.MaxDepth)
	}

	t.Logf("AST visualization:\n%s", ast.Visualize())
}

func TestBuildAST_AdvancedFilters(t *testing.T) {
	query := `{
		"query_type": "traversal",
		"nodes": [
			{
				"id": "i",
				"label": "Issue",
				"filters": {
					"created_at": { "op": "gte", "value": "2024-01-01" },
					"state": { "op": "in", "value": ["opened", "reopened"] },
					"title": { "op": "contains", "value": "bug" }
				}
			}
		],
		"relationships": [],
		"limit": 30
	}`

	ast, err := BuildAST(query)
	if err != nil {
		t.Fatalf("BuildAST failed: %v", err)
	}

	filters := ast.Nodes[0].Filters

	// Check created_at filter
	if f, ok := filters["created_at"]; !ok {
		t.Error("expected filter 'created_at'")
	} else {
		if f.IsSimple || f.Op != FilterOpGte {
			t.Errorf("expected op=gte, got IsSimple=%v, Op=%s", f.IsSimple, f.Op)
		}
	}

	// Check state filter
	if f, ok := filters["state"]; !ok {
		t.Error("expected filter 'state'")
	} else {
		if f.IsSimple || f.Op != FilterOpIn {
			t.Errorf("expected op=in, got IsSimple=%v, Op=%s", f.IsSimple, f.Op)
		}
	}

	// Check title filter
	if f, ok := filters["title"]; !ok {
		t.Error("expected filter 'title'")
	} else {
		if f.IsSimple || f.Op != FilterOpContains {
			t.Errorf("expected op=contains, got IsSimple=%v, Op=%s", f.IsSimple, f.Op)
		}
	}

	t.Logf("AST visualization:\n%s", ast.Visualize())
}

func TestBuildAST_MultiRelationshipUnion(t *testing.T) {
	query := `{
		"query_type": "traversal",
		"nodes": [
			{ "id": "source", "label": "Issue", "node_ids": [42] },
			{ "id": "related", "label": "Issue" }
		],
		"relationships": [
			{
				"type": ["BLOCKS", "RELATES_TO"],
				"from": "source",
				"to": "related",
				"direction": "both"
			}
		],
		"limit": 30
	}`

	ast, err := BuildAST(query)
	if err != nil {
		t.Fatalf("BuildAST failed: %v", err)
	}

	rel := ast.Relationships[0]
	if len(rel.Types) != 2 {
		t.Fatalf("expected 2 relationship types, got %d", len(rel.Types))
	}
	if rel.Types[0] != RelTypeBlocks || rel.Types[1] != RelTypeRelatesTo {
		t.Errorf("expected [BLOCKS, RELATES_TO], got %v", rel.Types)
	}
	if rel.Direction != DirectionBoth {
		t.Errorf("expected direction=both, got %s", rel.Direction)
	}

	t.Logf("AST visualization:\n%s", ast.Visualize())
}

func TestBuildAST_VariableLengthPath(t *testing.T) {
	query := `{
		"query_type": "traversal",
		"nodes": [
			{ "id": "start", "label": "Issue", "node_ids": [100] },
			{ "id": "blocked", "label": "Issue" }
		],
		"relationships": [
			{
				"type": "BLOCKS",
				"from": "start",
				"to": "blocked",
				"min_hops": 1,
				"max_hops": 3
			}
		],
		"limit": 20
	}`

	ast, err := BuildAST(query)
	if err != nil {
		t.Fatalf("BuildAST failed: %v", err)
	}

	rel := ast.Relationships[0]
	if rel.MinHops != 1 || rel.MaxHops != 3 {
		t.Errorf("expected hops=[1,3], got [%d,%d]", rel.MinHops, rel.MaxHops)
	}

	t.Logf("AST visualization:\n%s", ast.Visualize())
}

func TestBuildAST_DefaultValues(t *testing.T) {
	// Minimal query with many defaults
	query := `{
		"query_type": "traversal",
		"nodes": [
			{ "id": "n" }
		]
	}`

	ast, err := BuildAST(query)
	if err != nil {
		t.Fatalf("BuildAST failed: %v", err)
	}

	// Check default limit
	if ast.Limit != 30 {
		t.Errorf("expected default limit=30, got %d", ast.Limit)
	}

	// Check default id_property
	if ast.Nodes[0].IDProperty != "id" {
		t.Errorf("expected default id_property='id', got %q", ast.Nodes[0].IDProperty)
	}

	t.Logf("AST visualization:\n%s", ast.Visualize())
}

func TestBuildAST_CollectAggregation(t *testing.T) {
	query := `{
		"query_type": "aggregation",
		"nodes": [
			{ "id": "u", "label": "User" },
			{ "id": "p", "label": "Project" }
		],
		"relationships": [
			{
				"type": "PROJECT_MEMBER",
				"from": "u",
				"to": "p"
			}
		],
		"aggregations": [
			{
				"function": "collect",
				"target": "u",
				"property": "username",
				"group_by": "p",
				"alias": "members"
			},
			{
				"function": "count",
				"target": "u",
				"group_by": "p",
				"alias": "member_count"
			}
		],
		"limit": 10
	}`

	ast, err := BuildAST(query)
	if err != nil {
		t.Fatalf("BuildAST failed: %v", err)
	}

	if len(ast.Aggregations) != 2 {
		t.Fatalf("expected 2 aggregations, got %d", len(ast.Aggregations))
	}

	collectAgg := ast.Aggregations[0]
	if collectAgg.Function != AggFunctionCollect {
		t.Errorf("expected function=collect, got %s", collectAgg.Function)
	}
	if collectAgg.Property != "username" {
		t.Errorf("expected property=username, got %s", collectAgg.Property)
	}

	t.Logf("AST visualization:\n%s", ast.Visualize())
}
