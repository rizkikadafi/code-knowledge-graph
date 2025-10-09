use rmcp::model::Tool;
use std::borrow::Cow;
use std::sync::Arc;
use rmcp::model::object;
use serde_json::json;

fn main() {
    let tool = Tool {
        name: Cow::Borrowed("test"),
        description: Some(Cow::Borrowed("test")),
        input_schema: Arc::new(object(json!({}))),
        output_schema: None,
        annotations: None,
        // icons: ???,
        // title: ???,
    };
}
