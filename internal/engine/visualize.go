package engine

import (
	"fmt"
	"strings"
)

// Visualize returns a tree-like string representation of the AST
func (q *QueryAST) Visualize() string {
	var sb strings.Builder
	sb.WriteString("QueryAST\n")
	sb.WriteString(fmt.Sprintf("├── query_type: %s\n", q.QueryType))
	sb.WriteString(fmt.Sprintf("├── limit: %d\n", q.Limit))

	// Visualize nodes
	sb.WriteString(fmt.Sprintf("├── nodes (%d)\n", len(q.Nodes)))
	for i, node := range q.Nodes {
		isLast := i == len(q.Nodes)-1 && len(q.Relationships) == 0 && len(q.Aggregations) == 0 && q.Path == nil && q.OrderBy == nil && q.AggregationSort == nil
		prefix := "│   "
		if isLast {
			prefix = "    "
		}
		sb.WriteString(visualizeNode(&node, i, isLast, prefix))
	}

	// Visualize relationships
	if len(q.Relationships) > 0 {
		sb.WriteString(fmt.Sprintf("├── relationships (%d)\n", len(q.Relationships)))
		for i, rel := range q.Relationships {
			isLast := i == len(q.Relationships)-1 && len(q.Aggregations) == 0 && q.Path == nil && q.OrderBy == nil && q.AggregationSort == nil
			prefix := "│   "
			if isLast {
				prefix = "    "
			}
			sb.WriteString(visualizeRelationship(&rel, i, isLast, prefix))
		}
	}

	// Visualize aggregations
	if len(q.Aggregations) > 0 {
		sb.WriteString(fmt.Sprintf("├── aggregations (%d)\n", len(q.Aggregations)))
		for i, agg := range q.Aggregations {
			isLast := i == len(q.Aggregations)-1 && q.Path == nil && q.OrderBy == nil && q.AggregationSort == nil
			prefix := "│   "
			if isLast {
				prefix = "    "
			}
			sb.WriteString(visualizeAggregation(&agg, i, isLast, prefix))
		}
	}

	// Visualize path config
	if q.Path != nil {
		isLast := q.OrderBy == nil && q.AggregationSort == nil
		sb.WriteString(visualizePath(q.Path, isLast))
	}

	// Visualize order_by
	if q.OrderBy != nil {
		isLast := q.AggregationSort == nil
		sb.WriteString(visualizeOrderBy(q.OrderBy, isLast))
	}

	// Visualize aggregation_sort
	if q.AggregationSort != nil {
		sb.WriteString(visualizeAggregationSort(q.AggregationSort, true))
	}

	return sb.String()
}

func visualizeNode(node *NodeSelectorAST, index int, isLast bool, parentPrefix string) string {
	var sb strings.Builder
	connector := "├──"
	if isLast {
		connector = "└──"
	}

	sb.WriteString(fmt.Sprintf("│   %s [%d] id=%q", connector, index, node.ID))
	if node.Label != "" {
		sb.WriteString(fmt.Sprintf(" label=%s", node.Label))
	}
	sb.WriteString("\n")

	childPrefix := "│   │   "
	if isLast {
		childPrefix = "│       "
	}

	// Show node_ids if present
	if len(node.NodeIDs) > 0 {
		sb.WriteString(fmt.Sprintf("%s├── node_ids: %v\n", childPrefix, node.NodeIDs))
	}

	// Show id_range if present
	if node.IDRange != nil {
		sb.WriteString(fmt.Sprintf("%s├── id_range: [%d, %d]\n", childPrefix, node.IDRange.Start, node.IDRange.End))
	}

	// Show filters
	if len(node.Filters) > 0 {
		sb.WriteString(fmt.Sprintf("%s└── filters (%d)\n", childPrefix, len(node.Filters)))
		filterKeys := make([]string, 0, len(node.Filters))
		for k := range node.Filters {
			filterKeys = append(filterKeys, k)
		}
		for i, key := range filterKeys {
			filter := node.Filters[key]
			filterConn := "├──"
			if i == len(filterKeys)-1 {
				filterConn = "└──"
			}
			sb.WriteString(fmt.Sprintf("%s    %s %s: %s\n", childPrefix, filterConn, key, formatFilter(&filter)))
		}
	}

	return sb.String()
}

func visualizeRelationship(rel *RelationshipAST, index int, isLast bool, parentPrefix string) string {
	var sb strings.Builder
	connector := "├──"
	if isLast {
		connector = "└──"
	}

	typeStr := formatRelTypes(rel.Types)
	sb.WriteString(fmt.Sprintf("│   %s [%d] %s -[%s]-> %s\n", connector, index, rel.From, typeStr, rel.To))

	childPrefix := "│   │   "
	if isLast {
		childPrefix = "│       "
	}

	// Show hop configuration if non-default
	if rel.MinHops != 1 || rel.MaxHops != 1 {
		sb.WriteString(fmt.Sprintf("%s├── hops: [%d, %d]\n", childPrefix, rel.MinHops, rel.MaxHops))
	}

	// Show direction if not default
	if rel.Direction != DirectionOutgoing {
		sb.WriteString(fmt.Sprintf("%s├── direction: %s\n", childPrefix, rel.Direction))
	}

	// Show filters
	if len(rel.Filters) > 0 {
		sb.WriteString(fmt.Sprintf("%s└── filters (%d)\n", childPrefix, len(rel.Filters)))
		filterKeys := make([]string, 0, len(rel.Filters))
		for k := range rel.Filters {
			filterKeys = append(filterKeys, k)
		}
		for i, key := range filterKeys {
			filter := rel.Filters[key]
			filterConn := "├──"
			if i == len(filterKeys)-1 {
				filterConn = "└──"
			}
			sb.WriteString(fmt.Sprintf("%s    %s %s: %s\n", childPrefix, filterConn, key, formatFilter(&filter)))
		}
	}

	return sb.String()
}

func visualizeAggregation(agg *AggregationAST, index int, isLast bool, parentPrefix string) string {
	var sb strings.Builder
	connector := "├──"
	if isLast {
		connector = "└──"
	}

	sb.WriteString(fmt.Sprintf("│   %s [%d] %s", connector, index, agg.Function))
	if agg.Property != "" {
		sb.WriteString(fmt.Sprintf("(%s)", agg.Property))
	}
	if agg.Target != "" {
		sb.WriteString(fmt.Sprintf(" ON %s", agg.Target))
	}
	if agg.GroupBy != "" {
		sb.WriteString(fmt.Sprintf(" GROUP BY %s", agg.GroupBy))
	}
	if agg.Alias != "" {
		sb.WriteString(fmt.Sprintf(" AS %q", agg.Alias))
	}
	sb.WriteString("\n")

	return sb.String()
}

func visualizePath(path *PathConfigAST, isLast bool) string {
	var sb strings.Builder
	connector := "├──"
	if isLast {
		connector = "└──"
	}

	sb.WriteString(fmt.Sprintf("%s path\n", connector))

	prefix := "│   "
	if isLast {
		prefix = "    "
	}

	sb.WriteString(fmt.Sprintf("%s├── type: %s\n", prefix, path.Type))
	sb.WriteString(fmt.Sprintf("%s├── from: %s\n", prefix, path.From))
	sb.WriteString(fmt.Sprintf("%s├── to: %s\n", prefix, path.To))
	sb.WriteString(fmt.Sprintf("%s├── max_depth: %d\n", prefix, path.MaxDepth))

	if len(path.RelTypes) > 0 {
		sb.WriteString(fmt.Sprintf("%s└── rel_types: %v\n", prefix, path.RelTypes))
	}

	return sb.String()
}

func visualizeOrderBy(order *OrderByAST, isLast bool) string {
	var sb strings.Builder
	connector := "├──"
	if isLast {
		connector = "└──"
	}

	sb.WriteString(fmt.Sprintf("%s order_by: %s.%s %s\n", connector, order.Node, order.Property, order.Direction))

	return sb.String()
}

func visualizeAggregationSort(sort *AggregationSortAST, isLast bool) string {
	var sb strings.Builder
	connector := "├──"
	if isLast {
		connector = "└──"
	}

	sb.WriteString(fmt.Sprintf("%s aggregation_sort: agg[%d] %s\n", connector, sort.AggIndex, sort.Direction))

	return sb.String()
}

func formatFilter(filter *FilterAST) string {
	if filter.IsSimple {
		return fmt.Sprintf("== %v", filter.Value)
	}
	switch filter.Op {
	case FilterOpIsNull:
		return "IS NULL"
	case FilterOpIsNotNull:
		return "IS NOT NULL"
	default:
		return fmt.Sprintf("%s %v", filter.Op, filter.Value)
	}
}

func formatRelTypes(types []RelationshipTypeName) string {
	if len(types) == 1 {
		return string(types[0])
	}
	strs := make([]string, len(types))
	for i, t := range types {
		strs[i] = string(t)
	}
	return strings.Join(strs, "|")
}
