use serde::Serialize;

#[derive(Serialize)]
pub struct GetReferencesToolOutput {
    pub references: Vec<GetReferencesToolItemOutput>,
    pub summary: GetReferencesToolSummaryOutput,
}

impl GetReferencesToolOutput {
    pub fn empty() -> Self {
        Self {
            references: vec![],
            summary: GetReferencesToolSummaryOutput {
                total_found: 0,
                total_returned: 0,
                has_more: false,
            },
        }
    }
}

#[derive(Serialize)]
pub struct GetReferencesToolItemOutput {
    pub reference_type: String,
    pub location: String,
    pub context: String,
    pub info: GetReferencesToolItemInfoOutput,
}

#[derive(Serialize)]
pub struct GetReferencesToolItemInfoOutput {
    pub referenced_by: String,
    pub referenced_by_location: String,
    pub referenced_by_type: String,
    pub referenced_by_fqn: String,
}

#[derive(Serialize)]
pub struct GetReferencesToolSummaryOutput {
    pub total_found: u64,
    pub total_returned: u64,
    pub has_more: bool,
}
