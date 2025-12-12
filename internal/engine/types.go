package engine

// TODO: we need to decide how to actually generate the AST from the JSON schema
// should probably just recurse on the schema and emit the tree...
// TODO: need to define what the nodes in the tree should be based on the JSON schema

type ASTNode struct {
	Operation string // things like "select", "where", "from"
	Value     any
	Children  []ASTNode
}

// We won't explicitly have "joins" defined, and we'll also have patterns

// We can use the AST as a sort of IR (Intermediate Representation) for the query
