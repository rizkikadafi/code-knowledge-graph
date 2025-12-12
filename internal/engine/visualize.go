package engine

import (
	"fmt"
	"strings"
)

// VisualizeNode returns a tree-like string representation of any AST node
func VisualizeNode(n Node) string {
	var sb strings.Builder
	visualizeSQLNode(&sb, n, "", true)
	return sb.String()
}

func visualizeSQLNode(sb *strings.Builder, n Node, prefix string, isLast bool) {
	connector := "├── "
	if isLast {
		connector = "└── "
	}

	childPrefix := prefix + "│   "
	if isLast {
		childPrefix = prefix + "    "
	}

	switch v := n.(type) {
	case *Query:
		sb.WriteString(prefix + connector + "Query\n")

		// SELECT
		sb.WriteString(childPrefix + "├── SELECT\n")
		for i, sel := range v.Select {
			isLastSel := i == len(v.Select)-1
			selConn := "├── "
			if isLastSel {
				selConn = "└── "
			}
			if sel.Alias != "" {
				sb.WriteString(childPrefix + "│   " + selConn + fmt.Sprintf("%s AS %s\n", exprStr(sel.Expr), sel.Alias))
			} else {
				sb.WriteString(childPrefix + "│   " + selConn + exprStr(sel.Expr) + "\n")
			}
		}

		// FROM
		sb.WriteString(childPrefix + "├── FROM\n")
		visualizeTableRef(sb, v.From, childPrefix+"│   ", true)

		// WHERE
		if v.Where != nil {
			sb.WriteString(childPrefix + "├── WHERE\n")
			sb.WriteString(childPrefix + "│   └── " + exprStr(v.Where) + "\n")
		}

		// GROUP BY
		if len(v.GroupBy) > 0 {
			sb.WriteString(childPrefix + "├── GROUP BY\n")
			for i, g := range v.GroupBy {
				isLastG := i == len(v.GroupBy)-1
				gConn := "├── "
				if isLastG {
					gConn = "└── "
				}
				sb.WriteString(childPrefix + "│   " + gConn + exprStr(g) + "\n")
			}
		}

		// ORDER BY
		if len(v.OrderBy) > 0 {
			sb.WriteString(childPrefix + "├── ORDER BY\n")
			for i, o := range v.OrderBy {
				isLastO := i == len(v.OrderBy)-1
				oConn := "├── "
				if isLastO {
					oConn = "└── "
				}
				dir := "ASC"
				if o.Desc {
					dir = "DESC"
				}
				sb.WriteString(childPrefix + "│   " + oConn + fmt.Sprintf("%s %s\n", exprStr(o.Expr), dir))
			}
		}

		// LIMIT
		if v.Limit > 0 {
			sb.WriteString(childPrefix + "└── LIMIT " + fmt.Sprintf("%d\n", v.Limit))
		}

	case *RecursiveCTE:
		sb.WriteString(prefix + connector + fmt.Sprintf("WITH RECURSIVE %s\n", v.Name))

		sb.WriteString(childPrefix + "├── Base Case:\n")
		visualizeSQLNode(sb, v.Base, childPrefix+"│   ", false)

		sb.WriteString(childPrefix + fmt.Sprintf("├── Recursive Case (max_depth=%d):\n", v.MaxDepth))
		visualizeSQLNode(sb, v.Recursive, childPrefix+"│   ", false)

		sb.WriteString(childPrefix + "└── Final Query:\n")
		visualizeSQLNode(sb, v.Final, childPrefix+"    ", true)

	default:
		sb.WriteString(prefix + connector + fmt.Sprintf("%T\n", n))
	}
}

func visualizeTableRef(sb *strings.Builder, t TableRef, prefix string, isLast bool) {
	connector := "├── "
	if isLast {
		connector = "└── "
	}

	childPrefix := prefix + "│   "
	if isLast {
		childPrefix = prefix + "    "
	}

	switch v := t.(type) {
	case *TableScan:
		label := ""
		if v.TypeFilter != "" {
			label = fmt.Sprintf(" [%s]", v.TypeFilter)
		}
		sb.WriteString(prefix + connector + fmt.Sprintf("TableScan(%s AS %s)%s\n", v.Table, v.Alias, label))

	case *Join:
		sb.WriteString(prefix + connector + fmt.Sprintf("%s JOIN\n", v.Type))
		visualizeTableRef(sb, v.Left, childPrefix, false)
		visualizeTableRef(sb, v.Right, childPrefix, false)
		sb.WriteString(childPrefix + "└── ON " + exprStr(v.On) + "\n")
	}
}

// exprStr returns a concise string representation of an expression
func exprStr(e Expr) string {
	if e == nil {
		return "<nil>"
	}

	switch v := e.(type) {
	case *ColumnRef:
		return fmt.Sprintf("%s.%s", v.Table, v.Column)

	case *Literal:
		switch val := v.Value.(type) {
		case string:
			return fmt.Sprintf("'%s'", val)
		case []any:
			strs := make([]string, len(val))
			for i, item := range val {
				strs[i] = fmt.Sprintf("%v", item)
			}
			return "[" + strings.Join(strs, ", ") + "]"
		default:
			return fmt.Sprintf("%v", v.Value)
		}

	case *FuncCall:
		args := make([]string, len(v.Args))
		for i, arg := range v.Args {
			args[i] = exprStr(arg)
		}
		return fmt.Sprintf("%s(%s)", v.Name, strings.Join(args, ", "))

	case *BinaryOp:
		return fmt.Sprintf("(%s %s %s)", exprStr(v.Left), v.Op, exprStr(v.Right))

	case *UnaryOp:
		if v.Op == OpIsNull || v.Op == OpIsNotNull {
			return fmt.Sprintf("(%s %s)", exprStr(v.Expr), v.Op)
		}
		return fmt.Sprintf("(%s %s)", v.Op, exprStr(v.Expr))

	default:
		return fmt.Sprintf("%T", e)
	}
}

// PrettyPrintQuery returns a more readable SQL-like representation
func PrettyPrintQuery(q *Query) string {
	var sb strings.Builder

	// SELECT
	sb.WriteString("SELECT\n")
	for i, sel := range q.Select {
		sb.WriteString("  ")
		sb.WriteString(exprStr(sel.Expr))
		if sel.Alias != "" {
			sb.WriteString(" AS ")
			sb.WriteString(sel.Alias)
		}
		if i < len(q.Select)-1 {
			sb.WriteString(",")
		}
		sb.WriteString("\n")
	}

	// FROM
	sb.WriteString("FROM\n")
	sb.WriteString(tableRefStr(q.From, "  "))

	// WHERE
	if q.Where != nil {
		sb.WriteString("WHERE\n")
		sb.WriteString("  " + exprStr(q.Where) + "\n")
	}

	// GROUP BY
	if len(q.GroupBy) > 0 {
		sb.WriteString("GROUP BY\n")
		for i, g := range q.GroupBy {
			sb.WriteString("  " + exprStr(g))
			if i < len(q.GroupBy)-1 {
				sb.WriteString(",")
			}
			sb.WriteString("\n")
		}
	}

	// ORDER BY
	if len(q.OrderBy) > 0 {
		sb.WriteString("ORDER BY\n")
		for i, o := range q.OrderBy {
			sb.WriteString("  " + exprStr(o.Expr))
			if o.Desc {
				sb.WriteString(" DESC")
			}
			if i < len(q.OrderBy)-1 {
				sb.WriteString(",")
			}
			sb.WriteString("\n")
		}
	}

	// LIMIT
	if q.Limit > 0 {
		sb.WriteString(fmt.Sprintf("LIMIT %d\n", q.Limit))
	}

	return sb.String()
}

func tableRefStr(t TableRef, indent string) string {
	switch v := t.(type) {
	case *TableScan:
		filter := ""
		if v.TypeFilter != "" {
			filter = fmt.Sprintf(" WHERE label = '%s'", v.TypeFilter)
		}
		return fmt.Sprintf("%s%s AS %s%s\n", indent, v.Table, v.Alias, filter)

	case *Join:
		var sb strings.Builder
		sb.WriteString(tableRefStr(v.Left, indent))
		sb.WriteString(fmt.Sprintf("%s%s JOIN\n", indent, v.Type))
		sb.WriteString(tableRefStr(v.Right, indent+"  "))
		sb.WriteString(fmt.Sprintf("%sON %s\n", indent+"  ", exprStr(v.On)))
		return sb.String()

	default:
		return fmt.Sprintf("%s%T\n", indent, t)
	}
}
