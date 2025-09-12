use serde::Serialize;

#[derive(Serialize)]
pub struct GetReferencesToolOutput {
    pub references: Vec<GetReferencesToolItemOutput>,
    pub next_page: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_message: Option<String>,
}

impl GetReferencesToolOutput {
    pub fn empty() -> Self {
        Self {
            references: vec![],
            next_page: None,
            system_message: None,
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
