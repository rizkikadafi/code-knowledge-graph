export interface GraphNode {
  id: string;
  label: string;
  node_type: string;
  properties: Record<string, unknown>;
}

export interface GraphRelationship {
  id: string;
  source: string;
  target: string;
  relationship_type: string;
  properties: Record<string, unknown>;
}

export interface ProjectInfo {
  name: string;
  path: string;
  repository_name: string;
}

export interface GraphInitialSuccessResponse {
  nodes: GraphNode[];
  relationships: GraphRelationship[];
  project_info: ProjectInfo;
}

export interface GraphInitialBodyRequest {
  project_path: string;
  repository_name: string;
  limit?: number;
}
