package engine

// QueryType represents the type of graph query
type QueryType string

const (
	QueryTypeTraversal   QueryType = "traversal"
	QueryTypeAggregation QueryType = "aggregation"
	QueryTypePathFinding QueryType = "path_finding"
	QueryTypePattern     QueryType = "pattern"
)

// NodeLabel represents valid node labels (GitLab entity types)
type NodeLabel string

const (
	NodeLabelGroup                   NodeLabel = "Group"
	NodeLabelProject                 NodeLabel = "Project"
	NodeLabelBranch                  NodeLabel = "Branch"
	NodeLabelUser                    NodeLabel = "User"
	NodeLabelIssue                   NodeLabel = "Issue"
	NodeLabelIssueDescription        NodeLabel = "IssueDescription"
	NodeLabelIssueNote               NodeLabel = "IssueNote"
	NodeLabelMergeRequest            NodeLabel = "MergeRequest"
	NodeLabelMrDescription           NodeLabel = "MrDescription"
	NodeLabelMrNote                  NodeLabel = "MrNote"
	NodeLabelEpic                    NodeLabel = "Epic"
	NodeLabelEpicDescription         NodeLabel = "EpicDescription"
	NodeLabelCiPipeline              NodeLabel = "CiPipeline"
	NodeLabelCiStage                 NodeLabel = "CiStage"
	NodeLabelCiJob                   NodeLabel = "CiJob"
	NodeLabelCiPipelineVariable      NodeLabel = "CiPipelineVariable"
	NodeLabelCiRunner                NodeLabel = "CiRunner"
	NodeLabelCiRunnerMachine         NodeLabel = "CiRunnerMachine"
	NodeLabelVulnerability           NodeLabel = "Vulnerability"
	NodeLabelVulnerabilityFinding    NodeLabel = "VulnerabilityFinding"
	NodeLabelVulnerabilityScanner    NodeLabel = "VulnerabilityScanner"
	NodeLabelVulnerabilityIdentifier NodeLabel = "VulnerabilityIdentifier"
	NodeLabelVulnerabilityFeedback   NodeLabel = "VulnerabilityFeedback"
)

// RelationshipTypeName represents valid relationship types
type RelationshipTypeName string

const (
	RelTypeWildcard                 RelationshipTypeName = "*"
	RelTypeParentGroup              RelationshipTypeName = "PARENT_GROUP"
	RelTypeProjectToGroup           RelationshipTypeName = "PROJECT_TO_GROUP"
	RelTypeProjectMember            RelationshipTypeName = "PROJECT_MEMBER"
	RelTypeGroupMember              RelationshipTypeName = "GROUP_MEMBER"
	RelTypeAuthoredIssue            RelationshipTypeName = "AUTHORED_ISSUE"
	RelTypeAssignedToIssue          RelationshipTypeName = "ASSIGNED_TO_ISSUE"
	RelTypeAuthoredMR               RelationshipTypeName = "AUTHORED_MR"
	RelTypeAssignedToMR             RelationshipTypeName = "ASSIGNED_TO_MR"
	RelTypeMRReviewer               RelationshipTypeName = "MR_REVIEWER"
	RelTypeLinkedTo                 RelationshipTypeName = "LINKED_TO"
	RelTypeCloses                   RelationshipTypeName = "CLOSES"
	RelTypeIssueInProject           RelationshipTypeName = "ISSUE_IN_PROJECT"
	RelTypeMRToProject              RelationshipTypeName = "MR_TO_PROJECT"
	RelTypeProjectHasBranch         RelationshipTypeName = "PROJECT_HAS_BRANCH"
	RelTypeSourceBranch             RelationshipTypeName = "SOURCE_BRANCH"
	RelTypeTargetBranch             RelationshipTypeName = "TARGET_BRANCH"
	RelTypePushedBranch             RelationshipTypeName = "PUSHED_BRANCH"
	RelTypeEpicInGroup              RelationshipTypeName = "EPIC_IN_GROUP"
	RelTypeEpicParent               RelationshipTypeName = "EPIC_PARENT"
	RelTypeEpicHasIssue             RelationshipTypeName = "EPIC_HAS_ISSUE"
	RelTypeRelatedEpic              RelationshipTypeName = "RELATED_EPIC"
	RelTypeHasDescription           RelationshipTypeName = "HAS_DESCRIPTION"
	RelTypeNoteOn                   RelationshipTypeName = "NOTE_ON"
	RelTypeAuthored                 RelationshipTypeName = "AUTHORED"
	RelTypeAuthoredEpic             RelationshipTypeName = "AUTHORED_EPIC"
	RelTypeAssignedToEpic           RelationshipTypeName = "ASSIGNED_TO_EPIC"
	RelTypeCIPipelineToProject      RelationshipTypeName = "CI_PIPELINE_TO_PROJECT"
	RelTypeCIPipelineTriggeredBy    RelationshipTypeName = "CI_PIPELINE_TRIGGERED_BY"
	RelTypeCIPipelineToMR           RelationshipTypeName = "CI_PIPELINE_TO_MR"
	RelTypeCIPipelineHasStage       RelationshipTypeName = "CI_PIPELINE_HAS_STAGE"
	RelTypeCIStageHasJob            RelationshipTypeName = "CI_STAGE_HAS_JOB"
	RelTypeCIJobToPipeline          RelationshipTypeName = "CI_JOB_TO_PIPELINE"
	RelTypeCIJobToRunner            RelationshipTypeName = "CI_JOB_TO_RUNNER"
	RelTypeCIJobToRunnerMachine     RelationshipTypeName = "CI_JOB_TO_RUNNER_MACHINE"
	RelTypeCIRunnerMachineToRunner  RelationshipTypeName = "CI_RUNNER_MACHINE_TO_RUNNER"
	RelTypeCIRunnerToProject        RelationshipTypeName = "CI_RUNNER_TO_PROJECT"
	RelTypeCIRunnerToGroup          RelationshipTypeName = "CI_RUNNER_TO_GROUP"
	RelTypeCIPipelineHasVariable    RelationshipTypeName = "CI_PIPELINE_HAS_VARIABLE"
	RelTypeCIJobRunningOn           RelationshipTypeName = "CI_JOB_RUNNING_ON"
	RelTypeVulnerabilityInProject   RelationshipTypeName = "VULNERABILITY_IN_PROJECT"
	RelTypeVulnerabilityAuthor      RelationshipTypeName = "VULNERABILITY_AUTHOR"
	RelTypeVulnerabilityResolver    RelationshipTypeName = "VULNERABILITY_RESOLVER"
	RelTypeVulnerabilityConfirmer   RelationshipTypeName = "VULNERABILITY_CONFIRMER"
	RelTypeVulnerabilityDismisser   RelationshipTypeName = "VULNERABILITY_DISMISSER"
	RelTypeVulnerabilityHasFinding  RelationshipTypeName = "VULNERABILITY_HAS_FINDING"
	RelTypeFindingUsesScanner       RelationshipTypeName = "FINDING_USES_SCANNER"
	RelTypeFindingHasIdentifier     RelationshipTypeName = "FINDING_HAS_IDENTIFIER"
	RelTypeFindingInitialPipeline   RelationshipTypeName = "FINDING_INITIAL_PIPELINE"
	RelTypeFindingLatestPipeline    RelationshipTypeName = "FINDING_LATEST_PIPELINE"
	RelTypeVulnerabilityHasFeedback RelationshipTypeName = "VULNERABILITY_HAS_FEEDBACK"
	RelTypeFeedbackAuthor           RelationshipTypeName = "FEEDBACK_AUTHOR"
	RelTypeFeedbackPipeline         RelationshipTypeName = "FEEDBACK_PIPELINE"
	RelTypeFeedbackIssue            RelationshipTypeName = "FEEDBACK_ISSUE"
	RelTypeFeedbackMR               RelationshipTypeName = "FEEDBACK_MR"
	RelTypeVulnerabilityMRLink      RelationshipTypeName = "VULNERABILITY_MR_LINK"
	RelTypeVulnerabilityIssueLink   RelationshipTypeName = "VULNERABILITY_ISSUE_LINK"
	RelTypeBelongsTo                RelationshipTypeName = "BELONGS_TO"
	RelTypeBlocks                   RelationshipTypeName = "BLOCKS"
	RelTypeRelatesTo                RelationshipTypeName = "RELATES_TO"
)

// Direction represents relationship traversal direction
type Direction string

const (
	DirectionOutgoing Direction = "outgoing"
	DirectionIncoming Direction = "incoming"
	DirectionBoth     Direction = "both"
)

// AggFunction represents available aggregation functions
type AggFunction string

const (
	AggFunctionCount   AggFunction = "count"
	AggFunctionSum     AggFunction = "sum"
	AggFunctionAvg     AggFunction = "avg"
	AggFunctionMin     AggFunction = "min"
	AggFunctionMax     AggFunction = "max"
	AggFunctionCollect AggFunction = "collect"
)

// PathType represents path finding algorithm types
type PathType string

const (
	PathTypeShortest    PathType = "shortest"
	PathTypeAllShortest PathType = "all_shortest"
	PathTypeAny         PathType = "any"
)

// OrderDirection represents sort direction
type OrderDirection string

const (
	OrderDirectionASC  OrderDirection = "ASC"
	OrderDirectionDESC OrderDirection = "DESC"
)

// FilterOp represents filter operators
type FilterOp string

const (
	FilterOpEq         FilterOp = "eq"
	FilterOpGt         FilterOp = "gt"
	FilterOpLt         FilterOp = "lt"
	FilterOpGte        FilterOp = "gte"
	FilterOpLte        FilterOp = "lte"
	FilterOpIn         FilterOp = "in"
	FilterOpContains   FilterOp = "contains"
	FilterOpStartsWith FilterOp = "starts_with"
	FilterOpEndsWith   FilterOp = "ends_with"
	FilterOpIsNull     FilterOp = "is_null"
	FilterOpIsNotNull  FilterOp = "is_not_null"
)

// =============================================================================
// AST Node Types
// =============================================================================

// QueryAST is the root AST node representing a complete graph query
type QueryAST struct {
	QueryType       QueryType           `json:"query_type"`
	Nodes           []NodeSelectorAST   `json:"nodes"`
	Relationships   []RelationshipAST   `json:"relationships,omitempty"`
	Aggregations    []AggregationAST    `json:"aggregations,omitempty"`
	Path            *PathConfigAST      `json:"path,omitempty"`
	Limit           int                 `json:"limit,omitempty"`
	OrderBy         *OrderByAST         `json:"order_by,omitempty"`
	AggregationSort *AggregationSortAST `json:"aggregation_sort,omitempty"`
}

// NodeSelectorAST represents a node selector in the AST
type NodeSelectorAST struct {
	ID         string               `json:"id"`
	Label      NodeLabel            `json:"label,omitempty"`
	Filters    map[string]FilterAST `json:"filters,omitempty"`
	NodeIDs    []int                `json:"node_ids,omitempty"`
	IDRange    *IDRangeAST          `json:"id_range,omitempty"`
	IDProperty string               `json:"id_property,omitempty"`
}

// IDRangeAST represents an ID range filter
type IDRangeAST struct {
	Start int `json:"start"`
	End   int `json:"end"`
}

// FilterAST represents a property filter
// It can be either a simple equality value or an operator-based filter
type FilterAST struct {
	// Value holds the filter value (for both simple equality and operator-based filters)
	Value any `json:"value,omitempty"`
	// Op holds the operator for operator-based filters
	Op FilterOp `json:"op,omitempty"`
	// IsSimple indicates this is a simple equality filter (no op specified)
	IsSimple bool `json:"-"`
}

// RelationshipAST represents a relationship selector in the AST
type RelationshipAST struct {
	Types     []RelationshipTypeName `json:"type"` // Normalized to always be an array
	From      string                 `json:"from"`
	To        string                 `json:"to"`
	MinHops   int                    `json:"min_hops,omitempty"`
	MaxHops   int                    `json:"max_hops,omitempty"`
	Direction Direction              `json:"direction,omitempty"`
	Filters   map[string]FilterAST   `json:"filters,omitempty"`
}

// AggregationAST represents an aggregation function in the AST
type AggregationAST struct {
	Function AggFunction `json:"function"`
	Target   string      `json:"target,omitempty"`
	GroupBy  string      `json:"group_by,omitempty"`
	Property string      `json:"property,omitempty"`
	Alias    string      `json:"alias,omitempty"`
}

// PathConfigAST represents path finding configuration
type PathConfigAST struct {
	Type     PathType               `json:"type"`
	From     string                 `json:"from"`
	To       string                 `json:"to"`
	MaxDepth int                    `json:"max_depth"`
	RelTypes []RelationshipTypeName `json:"rel_types,omitempty"`
}

// OrderByAST represents result ordering
type OrderByAST struct {
	Node      string         `json:"node"`
	Property  string         `json:"property"`
	Direction OrderDirection `json:"direction,omitempty"`
}

// AggregationSortAST represents aggregation output ordering
type AggregationSortAST struct {
	AggIndex  int            `json:"agg_index"`
	Direction OrderDirection `json:"direction,omitempty"`
}
