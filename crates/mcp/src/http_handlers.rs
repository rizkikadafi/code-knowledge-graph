use crate::service::McpService;
use rmcp::model::{
    CallToolRequest, ErrorCode, ErrorData, InitializeRequest, JsonObject, JsonRpcMessage, Message,
    NumberOrString, PaginatedRequestParam, WithMeta, object,
};
use serde::Serialize;
use serde_json::Value;

pub fn handle_mcp_request(service: &McpService, request: Value) -> Value {
    let method = request["method"].as_str().unwrap();
    let id = serde_json::from_value::<NumberOrString>(request["id"].clone()).unwrap();

    let message: JsonRpcMessage = match method {
        "initialize" => {
            let request = serde_json::from_value::<InitializeRequest>(request).unwrap();

            let result = service.initialize(request);

            Message::Response(to_json_object(result), id).into_json_rpc_message()
        }
        "notifications/initialized" => {
            service.on_initialized();

            Message::Response(empty_result(), id).into_json_rpc_message()
        }
        "tools/list" => {
            let request = serde_json::from_value::<PaginatedRequestParam>(request).unwrap();

            let result = service.list_tools(request);

            match result {
                Ok(tools) => Message::Response(to_json_object(tools), id).into_json_rpc_message(),
                Err(error) => Message::Error(error, id).into_json_rpc_message(),
            }
        }
        "tools/call" => {
            let request = serde_json::from_value::<CallToolRequest>(request).unwrap();

            let result = service.call_tool(request.params);

            match result {
                Ok(result) => Message::Response(to_json_object(result), id).into_json_rpc_message(),
                Err(error) => Message::Error(error, id).into_json_rpc_message(),
            }
        }
        _ => Message::Error(
            ErrorData::new(
                ErrorCode::INVALID_REQUEST,
                format!("Method not found: {method}"),
                None,
            ),
            id,
        )
        .into_json_rpc_message(),
    };

    serde_json::to_value(message).unwrap()
}

pub fn handle_mcp_batch(requests: Vec<Value>, service: &McpService) -> Vec<Value> {
    let mut responses = Vec::new();

    for request in requests {
        let response = handle_mcp_request(service, request);
        responses.push(response);
    }

    responses
}

pub fn empty_result() -> WithMeta<JsonObject, JsonObject> {
    WithMeta {
        inner: JsonObject::new(),
        _meta: None,
    }
}

pub fn to_json_object<T: Serialize>(result: T) -> WithMeta<JsonObject, JsonObject> {
    WithMeta {
        inner: object(serde_json::to_value(result).unwrap()),
        _meta: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_handle_initialize_request() {
        let service = McpService;
        let request = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "initialize",
            "id": 1,
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {
                    "tools": true
                },
                "clientInfo": {
                    "name": "test-client",
                    "version": "1.0.0"
                }
            }
        });

        let response = handle_mcp_request(&service, request);

        assert_eq!(response["id"], 1);
        assert_eq!(
            response["result"]["capabilities"]["tools"]["listChanged"],
            false
        );
    }

    #[test]
    fn test_on_initialized() {
        let service = McpService;
        let request = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "notifications/initialized",
            "params": {}
        });

        let response = handle_mcp_request(&service, request);

        assert_eq!(response["id"], 1);
    }

    #[test]
    fn test_list_tools() {
        let service = McpService;
        let request = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/list",
            "params": {}
        });

        let response = handle_mcp_request(&service, request);

        assert_eq!(response["id"], 1);
        assert_eq!(response["result"]["tools"].as_array().unwrap().len(), 4);
    }

    #[test]
    fn test_list_tools_with_pagination() {
        let service = McpService;
        let request = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/list",
            "params": {
                "cursor": "1"
            }
        });

        let response = handle_mcp_request(&service, request);

        assert_eq!(response["id"], 1);
        assert_eq!(response["result"]["tools"].as_array().unwrap().len(), 4);
    }

    #[test]
    fn test_call_tool() {
        let service = McpService;
        let request = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "knowledge-graph-neighbours",
                "arguments": {
                    "fqn": "com.example.User",
                    "max_results": 10
                }
            }
        });

        let response = handle_mcp_request(&service, request);

        assert_eq!(response["id"], 1);
    }

    #[test]
    fn test_call_tool_with_invalid_name() {
        let service = McpService;
        let request = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "invalid-tool",
                "arguments": {}
            }
        });

        let response = handle_mcp_request(&service, request);

        assert_eq!(response["id"], 1);
        assert_eq!(response["result"]["isError"], true);
        assert_eq!(
            response["result"]["content"][0]["text"],
            "Method not found: invalid-tool"
        );
    }

    #[test]
    fn test_call_batch_of_tools() {
        let service = McpService;
        let request1 = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "knowledge-graph-neighbours",
                "arguments": {
                    "fqn": "com.example.User",
                    "max_results": 10
                }
            }
        });

        let request2 = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "knowledge-graph-neighbours",
                "arguments": {
                    "fqn": "com.example.User",
                    "max_results": 6
                }
            }
        });

        let response = handle_mcp_batch(vec![request1, request2], &service);

        assert_eq!(response[0]["id"], 1);
        assert_eq!(response[1]["id"], 2);
    }
}
