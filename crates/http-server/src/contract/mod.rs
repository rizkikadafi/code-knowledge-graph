//! # HTTP Server Contract System
//!
//! This module provides a type-safe contract system for defining HTTP endpoints with
//! compile-time TypeScript generation. It separates request handling into body and
//! query parameters for maximum flexibility.
//!
//! ## Core Concepts
//!
//! ### EndpointContract Trait
//! All endpoints must implement the `EndpointContract` trait which defines:
//! - `METHOD`: HTTP method (GET, POST, etc.)
//! - `PATH`: URL path as a string literal
//! - `BodyRequest`: Type for request body parameters (use `EmptyRequest` if not needed)
//! - `QueryRequest`: Type for query parameters (use `EmptyRequest` if not needed)  
//! - `Response`: Response type with status code variants
//!
//! ### Request Types
//! - **Path Request**: Dynamic URL segments (e.g., `/users/{id}` where `id` is a parameter)
//! - **Body Request**: Data sent in the request body (typically for POST/PUT/PATCH)
//! - **Query Request**: URL query parameters (e.g., `/api/users?limit=10&offset=20`)
//! - **EmptyRequest**: Use when no parameters are needed
//!
//! ## Usage Examples
//!
//! ### Simple GET Endpoint (no parameters)
//! ```rust,ignore
//! use http_server::define_endpoint;
//! use http_server::contract::EmptyRequest;
//!
//! define_endpoint! {
//!     GetHealthEndpoint,
//!     GetHealthEndpointDef,
//!     Get,
//!     "/health",
//!     ts_path_type = "\"/health\"",
//!     PathRequest = EmptyRequest,
//!     BodyRequest = EmptyRequest,
//!     QueryRequest = EmptyRequest,
//!     Response = HealthResponse
//! }
//! ```
//! 
//! This will create a typescript type like:
//! 
//! ```typescript
//! export type GetHealthEndpointDef = { 
//!   method: HttpMethod, 
//!   path: "/health", 
//!   path_request: EmptyRequest,
//!   body_request: EmptyRequest, 
//!   query_request: EmptyRequest, 
//!   responses: HealthResponse 
//! };
//! ```
//!
//! ### GET Endpoint with Path Parameters
//! ```rust,ignore
//! #[derive(Deserialize, Serialize, TS, Default)]
//! pub struct UserPathParams {
//!     pub id: String,
//! }
//! 
//! define_endpoint! {
//!     GetUserEndpoint,
//!     GetUserEndpointDef,
//!     Get,
//!     "/users/{id}",
//!     ts_path_type = "\"/users/${string}\"",
//!     PathRequest = UserPathParams,
//!     BodyRequest = EmptyRequest,
//!     QueryRequest = EmptyRequest,
//!     Response = UserResponse
//! }
//! ```
//!
//! ### POST Endpoint with Body Parameters
//! ```rust,ignore
//! define_endpoint! {
//!     CreateUserEndpoint,
//!     CreateUserEndpointDef,
//!     Post,
//!     "/users",
//!     ts_path_type = "\"/users\"",
//!     PathRequest = EmptyRequest,
//!     BodyRequest = CreateUserRequest,
//!     QueryRequest = EmptyRequest,
//!     Response = UserResponse
//! }
//! ```
//!
//! ### GET Endpoint with Query Parameters
//! ```rust,ignore
//! define_endpoint! {
//!     ListUsersEndpoint,
//!     ListUsersEndpointDef,
//!     Get,
//!     "/users",
//!     ts_path_type = "\"/users\"",
//!     PathRequest = EmptyRequest,
//!     BodyRequest = EmptyRequest,
//!     QueryRequest = UserQueryParams,
//!     Response = UsersListResponse
//! }
//! ```
//!
//! ### Complex Endpoint with All Parameter Types
//! ```rust,ignore
//! define_endpoint! {
//!     UpdateUserEndpoint,
//!     UpdateUserEndpointDef,
//!     Put,
//!     "/users/{id}",
//!     ts_path_type = "\"/users/${string}\"",
//!     PathRequest = UserPathParams,
//!     BodyRequest = UpdateUserRequest,
//!     QueryRequest = UpdateQueryParams,
//!     Response = UserResponse
//! }
//! ```
//!
//! ## TypeScript Generation
//!
//! The contract system automatically generates TypeScript types with:
//! - String literal types for paths (e.g., `"/users"` instead of `string`)
//! - Template literal types for parameterized paths (e.g., `/users/${string}`)
//! - Proper typing for body_request and query_request fields
//! - Response type variants matching your Rust definitions
//!
//! ## Response Type Patterns
//!
//! Response types should use serde field renaming for HTTP status codes:
//! ```rust,ignore
//! use serde::Serialize;
//! use ts_rs::TS;
//! 
//! #[derive(Serialize, TS, Default)]
//! pub struct MyEndpointResponses {
//!     #[serde(rename = "200")]
//!     #[serde(skip_serializing_if = "Option::is_none")]
//!     pub ok: Option<SuccessResponse>,
//!     
//!     #[serde(rename = "400")]
//!     #[serde(skip_serializing_if = "Option::is_none")]
//!     pub bad_request: Option<ErrorResponse>,
//!     
//!     #[serde(rename = "500")]
//!     #[serde(skip_serializing_if = "Option::is_none")]
//!     pub internal_server_error: Option<ErrorResponse>,
//! }
//! ```

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Serialize, Deserialize, TS, Clone, Debug)]
#[ts(export, export_to = "bindings/api.ts")]
pub enum HttpMethod {
    #[serde(rename = "GET")]
    Get,
    #[serde(rename = "POST")]
    Post,
}

pub trait ApiRequest:
    Serialize + for<'de> Deserialize<'de> + TS + Default + Send + Sync + 'static
{
}
impl<T> ApiRequest for T where
    T: Serialize + for<'de> Deserialize<'de> + TS + Default + Send + Sync + 'static
{
}

#[derive(Serialize, Deserialize, TS, Default, Debug, Clone)]
#[ts(export, export_to = "bindings/api.ts")]
pub struct EmptyRequest;

pub trait ApiResponse: Serialize + TS + Default + Send + Sync + 'static {}
impl<T> ApiResponse for T where T: Serialize + TS + Default + Send + Sync + 'static {}

pub trait EndpointContract {
    const METHOD: HttpMethod;
    const PATH: &'static str;

    type PathRequest: ApiRequest;
    type BodyRequest: ApiRequest;
    type QueryRequest: ApiRequest;
    type Response: ApiResponse;
}

#[derive(Serialize, TS)]
#[ts(export, export_to = "bindings/api.ts")]
pub struct EndpointDefinition<PathReq, BodyReq, QueryReq, Resp> {
    pub method: HttpMethod,
    pub path: String,
    pub path_request: Option<PathReq>,
    pub body_request: Option<BodyReq>,
    pub query_request: Option<QueryReq>,
    pub responses: Resp,
}

#[macro_export]
macro_rules! define_endpoint {
    (
        $endpoint_name:ident,
        $def_name:ident,
        $method:ident,
        $path:literal,
        ts_path_type = $ts_path_type:literal,
        PathRequest = $path_req_ty:ty,
        BodyRequest = $body_req_ty:ty,
        QueryRequest = $query_req_ty:ty,
        Response = $resp_ty:ty
    ) => {
        pub struct $endpoint_name;

        impl $crate::contract::EndpointContract for $endpoint_name {
            const METHOD: $crate::contract::HttpMethod = $crate::contract::HttpMethod::$method;
            const PATH: &'static str = $path;
            type PathRequest = $path_req_ty;
            type BodyRequest = $body_req_ty;
            type QueryRequest = $query_req_ty;
            type Response = $resp_ty;
        }

        #[derive(serde::Serialize, ts_rs::TS)]
        #[ts(export, export_to = "bindings/api.ts")]
        pub struct $def_name {
            pub method: $crate::contract::HttpMethod,
            #[ts(type = $ts_path_type)]
            pub path: String,
            pub path_request: $path_req_ty,
            pub body_request: $body_req_ty,
            pub query_request: $query_req_ty,
            pub responses: $resp_ty,
        }

        impl Default for $def_name {
            fn default() -> Self {
                Self {
                    method: $crate::contract::HttpMethod::$method,
                    path: $path.to_string(),
                    path_request: <$path_req_ty>::default(),
                    body_request: <$body_req_ty>::default(),
                    query_request: <$query_req_ty>::default(),
                    responses: <$resp_ty>::default(),
                }
            }
        }
    };
} 