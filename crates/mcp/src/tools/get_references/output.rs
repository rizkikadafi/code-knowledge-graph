pub struct GetReferencesToolOutput {
    references: Vec<GetReferencesToolItemOutput>,
    summary: GetReferencesToolSummaryOutput,
}

pub struct GetReferencesToolItemOutput {
    reference_type: String,
    location: String,
    context: String,
    info: GetReferencesToolItemInfoOutput,
}

pub enum GetReferencesToolItemInfoOutput {
    Call {
        referenced_by: String,
        referenced_by_type: String,
        referenced_by_fqn: String,
    },
    Import {},
}

pub struct GetReferencesToolSummaryOutput {
    total_found: u64,
    total_returned: u64,
    has_more: bool,
}
