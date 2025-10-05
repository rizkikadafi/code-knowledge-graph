pub mod issue_links;
pub mod issues;
pub mod merge_requests;
pub mod merge_requests_closing_issues;
pub mod namespaces;
pub mod notes;
pub mod projects;
pub mod users;

pub use issue_links::IssueLinksHandler;
pub use issues::IssuesHandler;
pub use merge_requests::MergeRequestsHandler;
pub use merge_requests_closing_issues::MergeRequestsClosingIssuesHandler;
pub use namespaces::NamespacesHandler;
pub use notes::NotesHandler;
pub use projects::ProjectsHandler;
pub use users::UsersHandler;
