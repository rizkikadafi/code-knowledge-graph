pub mod users;
pub mod namespaces;
pub mod projects;
pub mod issues;
pub mod merge_requests;
pub mod merge_requests_closing_issues;
pub mod issue_links;
pub mod notes;

pub use users::UsersHandler;
pub use namespaces::NamespacesHandler;
pub use projects::ProjectsHandler;
pub use issues::IssuesHandler;
pub use merge_requests::MergeRequestsHandler;
pub use merge_requests_closing_issues::MergeRequestsClosingIssuesHandler;
pub use issue_links::IssueLinksHandler;
pub use notes::NotesHandler;
