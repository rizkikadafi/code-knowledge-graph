use crate::endpoints::{
    root::RootEndpointDef,
    workspace_index::WorkspaceIndexEndpointDef,
    workspace_load::WorkspaceLoadEndpointDef,
};
use serde::Serialize;
use ts_rs::TS;

#[derive(Serialize, TS)]
#[ts(export, export_to = "bindings/api.ts")]
pub struct ApiContract {
    pub root: RootEndpointDef,
    pub workspace_load: WorkspaceLoadEndpointDef,
    pub workspace_index: WorkspaceIndexEndpointDef,
}

impl Default for ApiContract {
    fn default() -> Self {
        Self {
            root: RootEndpointDef::default(),
            workspace_load: WorkspaceLoadEndpointDef::default(),
            workspace_index: WorkspaceIndexEndpointDef::default(),
        }
    }
}
