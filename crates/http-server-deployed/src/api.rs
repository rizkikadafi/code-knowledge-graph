use crate::endpoints::graph::{
    graph_initial::GraphInitialEndpointDef, graph_neighbors::GraphNeighborsEndpointDef,
    graph_search::GraphSearchEndpointDef, graph_stats::GraphStatsEndpointDef,
};
use serde::Serialize;
use ts_rs::TS;

#[derive(Serialize, TS)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
#[derive(Default)]
pub struct ApiContract {
    pub graph_initial: GraphInitialEndpointDef,
    pub graph_neighbors: GraphNeighborsEndpointDef,
    pub graph_search: GraphSearchEndpointDef,
    pub graph_stats: GraphStatsEndpointDef,
}
