package engine

import (
	"encoding/json"
	"fmt"
)

// BuildAST converts validated JSON query data into an AST
func BuildAST(jsonData string) (*QueryAST, error) {
	// First, unmarshal into raw structure to handle polymorphic types
	var raw rawQuery
	if err := json.Unmarshal([]byte(jsonData), &raw); err != nil {
		return nil, fmt.Errorf("failed to unmarshal query: %w", err)
	}

	ast := &QueryAST{
		QueryType: QueryType(raw.QueryType),
		Limit:     raw.Limit,
	}

	// Set default limit if not specified
	if ast.Limit == 0 {
		ast.Limit = 30
	}

	// Parse nodes
	nodes, err := parseNodes(raw.Nodes)
	if err != nil {
		return nil, fmt.Errorf("failed to parse nodes: %w", err)
	}
	ast.Nodes = nodes

	// Parse relationships
	if len(raw.Relationships) > 0 {
		rels, err := parseRelationships(raw.Relationships)
		if err != nil {
			return nil, fmt.Errorf("failed to parse relationships: %w", err)
		}
		ast.Relationships = rels
	}

	// Parse aggregations
	if len(raw.Aggregations) > 0 {
		aggs, err := parseAggregations(raw.Aggregations)
		if err != nil {
			return nil, fmt.Errorf("failed to parse aggregations: %w", err)
		}
		ast.Aggregations = aggs
	}

	// Parse path config
	if raw.Path != nil {
		path, err := parsePathConfig(raw.Path)
		if err != nil {
			return nil, fmt.Errorf("failed to parse path config: %w", err)
		}
		ast.Path = path
	}

	// Parse order_by
	if raw.OrderBy != nil {
		orderBy, err := parseOrderBy(raw.OrderBy)
		if err != nil {
			return nil, fmt.Errorf("failed to parse order_by: %w", err)
		}
		ast.OrderBy = orderBy
	}

	// Parse aggregation_sort
	if raw.AggregationSort != nil {
		aggSort, err := parseAggregationSort(raw.AggregationSort)
		if err != nil {
			return nil, fmt.Errorf("failed to parse aggregation_sort: %w", err)
		}
		ast.AggregationSort = aggSort
	}

	return ast, nil
}

// =============================================================================
// Internal parsing helpers
// =============================================================================

// rawQuery is used for initial JSON unmarshaling
type rawQuery struct {
	QueryType       string            `json:"query_type"`
	Nodes           []json.RawMessage `json:"nodes"`
	Relationships   []json.RawMessage `json:"relationships,omitempty"`
	Aggregations    []json.RawMessage `json:"aggregations,omitempty"`
	Path            json.RawMessage   `json:"path,omitempty"`
	Limit           int               `json:"limit,omitempty"`
	OrderBy         json.RawMessage   `json:"order_by,omitempty"`
	AggregationSort json.RawMessage   `json:"aggregation_sort,omitempty"`
}

// rawNodeSelector handles the raw JSON node structure
type rawNodeSelector struct {
	ID         string                     `json:"id"`
	Label      string                     `json:"label,omitempty"`
	Filters    map[string]json.RawMessage `json:"filters,omitempty"`
	NodeIDs    []int                      `json:"node_ids,omitempty"`
	IDRange    *IDRangeAST                `json:"id_range,omitempty"`
	IDProperty string                     `json:"id_property,omitempty"`
}

// rawRelationship handles relationship type being string or array
type rawRelationship struct {
	Type      json.RawMessage            `json:"type"`
	From      string                     `json:"from"`
	To        string                     `json:"to"`
	MinHops   int                        `json:"min_hops,omitempty"`
	MaxHops   int                        `json:"max_hops,omitempty"`
	Direction string                     `json:"direction,omitempty"`
	Filters   map[string]json.RawMessage `json:"filters,omitempty"`
}

// rawAggregation for aggregation parsing
type rawAggregation struct {
	Function string `json:"function"`
	Target   string `json:"target,omitempty"`
	GroupBy  string `json:"group_by,omitempty"`
	Property string `json:"property,omitempty"`
	Alias    string `json:"alias,omitempty"`
}

// rawPathConfig for path configuration
type rawPathConfig struct {
	Type     string   `json:"type"`
	From     string   `json:"from"`
	To       string   `json:"to"`
	MaxDepth int      `json:"max_depth"`
	RelTypes []string `json:"rel_types,omitempty"`
}

// rawOrderBy for order specification
type rawOrderBy struct {
	Node      string `json:"node"`
	Property  string `json:"property"`
	Direction string `json:"direction,omitempty"`
}

// rawAggregationSort for aggregation sorting
type rawAggregationSort struct {
	AggIndex  int    `json:"agg_index"`
	Direction string `json:"direction,omitempty"`
}

func parseNodes(rawNodes []json.RawMessage) ([]NodeSelectorAST, error) {
	nodes := make([]NodeSelectorAST, 0, len(rawNodes))

	for i, raw := range rawNodes {
		var rawNode rawNodeSelector
		if err := json.Unmarshal(raw, &rawNode); err != nil {
			return nil, fmt.Errorf("node %d: %w", i, err)
		}

		node := NodeSelectorAST{
			ID:         rawNode.ID,
			Label:      NodeLabel(rawNode.Label),
			NodeIDs:    rawNode.NodeIDs,
			IDRange:    rawNode.IDRange,
			IDProperty: rawNode.IDProperty,
		}

		// Set default id_property
		if node.IDProperty == "" {
			node.IDProperty = "id"
		}

		// Parse filters
		if len(rawNode.Filters) > 0 {
			filters, err := parseFilters(rawNode.Filters)
			if err != nil {
				return nil, fmt.Errorf("node %d filters: %w", i, err)
			}
			node.Filters = filters
		}

		nodes = append(nodes, node)
	}

	return nodes, nil
}

func parseFilters(rawFilters map[string]json.RawMessage) (map[string]FilterAST, error) {
	filters := make(map[string]FilterAST, len(rawFilters))

	for key, raw := range rawFilters {
		filter, err := parseFilter(raw)
		if err != nil {
			return nil, fmt.Errorf("filter %q: %w", key, err)
		}
		filters[key] = filter
	}

	return filters, nil
}

func parseFilter(data json.RawMessage) (FilterAST, error) {
	// First try to unmarshal as an operator-based filter (object with "op" field)
	var opFilter struct {
		Op    string `json:"op"`
		Value any    `json:"value,omitempty"`
	}
	if err := json.Unmarshal(data, &opFilter); err == nil && opFilter.Op != "" {
		return FilterAST{
			Op:       FilterOp(opFilter.Op),
			Value:    opFilter.Value,
			IsSimple: false,
		}, nil
	}

	// Otherwise, treat as simple equality value
	var simpleValue any
	if err := json.Unmarshal(data, &simpleValue); err != nil {
		return FilterAST{}, fmt.Errorf("failed to parse filter: %w", err)
	}

	return FilterAST{
		Value:    simpleValue,
		IsSimple: true,
	}, nil
}

func parseRelationships(rawRels []json.RawMessage) ([]RelationshipAST, error) {
	rels := make([]RelationshipAST, 0, len(rawRels))

	for i, raw := range rawRels {
		var rawRel rawRelationship
		if err := json.Unmarshal(raw, &rawRel); err != nil {
			return nil, fmt.Errorf("relationship %d: %w", i, err)
		}

		// Parse relationship type(s)
		types, err := parseRelationshipTypes(rawRel.Type)
		if err != nil {
			return nil, fmt.Errorf("relationship %d type: %w", i, err)
		}

		rel := RelationshipAST{
			Types:   types,
			From:    rawRel.From,
			To:      rawRel.To,
			MinHops: rawRel.MinHops,
			MaxHops: rawRel.MaxHops,
		}

		// Set defaults
		if rel.MinHops == 0 {
			rel.MinHops = 1
		}
		if rel.MaxHops == 0 {
			rel.MaxHops = 1
		}

		// Parse direction
		if rawRel.Direction != "" {
			rel.Direction = Direction(rawRel.Direction)
		} else {
			rel.Direction = DirectionOutgoing
		}

		// Parse filters
		if len(rawRel.Filters) > 0 {
			filters, err := parseFilters(rawRel.Filters)
			if err != nil {
				return nil, fmt.Errorf("relationship %d filters: %w", i, err)
			}
			rel.Filters = filters
		}

		rels = append(rels, rel)
	}

	return rels, nil
}

func parseRelationshipTypes(data json.RawMessage) ([]RelationshipTypeName, error) {
	// Try as single string first
	var single string
	if err := json.Unmarshal(data, &single); err == nil {
		return []RelationshipTypeName{RelationshipTypeName(single)}, nil
	}

	// Try as array of strings
	var arr []string
	if err := json.Unmarshal(data, &arr); err != nil {
		return nil, fmt.Errorf("relationship type must be string or array of strings: %w", err)
	}

	result := make([]RelationshipTypeName, len(arr))
	for i, s := range arr {
		result[i] = RelationshipTypeName(s)
	}
	return result, nil
}

func parseAggregations(rawAggs []json.RawMessage) ([]AggregationAST, error) {
	aggs := make([]AggregationAST, 0, len(rawAggs))

	for i, raw := range rawAggs {
		var rawAgg rawAggregation
		if err := json.Unmarshal(raw, &rawAgg); err != nil {
			return nil, fmt.Errorf("aggregation %d: %w", i, err)
		}

		agg := AggregationAST{
			Function: AggFunction(rawAgg.Function),
			Target:   rawAgg.Target,
			GroupBy:  rawAgg.GroupBy,
			Property: rawAgg.Property,
			Alias:    rawAgg.Alias,
		}

		aggs = append(aggs, agg)
	}

	return aggs, nil
}

func parsePathConfig(raw json.RawMessage) (*PathConfigAST, error) {
	var rawPath rawPathConfig
	if err := json.Unmarshal(raw, &rawPath); err != nil {
		return nil, err
	}

	path := &PathConfigAST{
		Type:     PathType(rawPath.Type),
		From:     rawPath.From,
		To:       rawPath.To,
		MaxDepth: rawPath.MaxDepth,
	}

	// Convert rel_types
	if len(rawPath.RelTypes) > 0 {
		path.RelTypes = make([]RelationshipTypeName, len(rawPath.RelTypes))
		for i, rt := range rawPath.RelTypes {
			path.RelTypes[i] = RelationshipTypeName(rt)
		}
	}

	return path, nil
}

func parseOrderBy(raw json.RawMessage) (*OrderByAST, error) {
	var rawOrder rawOrderBy
	if err := json.Unmarshal(raw, &rawOrder); err != nil {
		return nil, err
	}

	order := &OrderByAST{
		Node:     rawOrder.Node,
		Property: rawOrder.Property,
	}

	if rawOrder.Direction != "" {
		order.Direction = OrderDirection(rawOrder.Direction)
	} else {
		order.Direction = OrderDirectionASC
	}

	return order, nil
}

func parseAggregationSort(raw json.RawMessage) (*AggregationSortAST, error) {
	var rawSort rawAggregationSort
	if err := json.Unmarshal(raw, &rawSort); err != nil {
		return nil, err
	}

	sort := &AggregationSortAST{
		AggIndex: rawSort.AggIndex,
	}

	if rawSort.Direction != "" {
		sort.Direction = OrderDirection(rawSort.Direction)
	} else {
		sort.Direction = OrderDirectionASC
	}

	return sort, nil
}
