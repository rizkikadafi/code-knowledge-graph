#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

mod cli;
mod commands;
mod utils;

use crate::commands::{clean, index, list, query, remove, server};
use cli::{Commands, DevToolsCommands, GkgCli, ServerCommands, ServerStartArgs};
use database::kuzu::database::KuzuDatabase;
use event_bus::EventBus;
use monitoring::LogMode;
use std::process;
use std::sync::Arc;
use tracing::error;
use workspace_manager::WorkspaceManager;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = GkgCli::parse_args();

    let verbose = match &cli.command {
        Commands::Index { verbose, .. } => *verbose,
        Commands::Server {
            action: Some(ServerCommands::Start(args)),
            ..
        } => args.verbose,
        Commands::Server {
            action: Some(ServerCommands::Stop),
            ..
        } => false,
        Commands::Server { action: None, .. } => false,
        Commands::Remove { .. } => false,
        Commands::Clean => false,
        Commands::DevTools { .. } => false,
    };

    let mode = match &cli.command {
        Commands::Index { .. } => LogMode::Cli,
        Commands::Server { action } => match action {
            Some(ServerCommands::Start(args)) => {
                if args.detached {
                    LogMode::ServerBackground
                } else {
                    LogMode::ServerForeground
                }
            }
            Some(ServerCommands::Stop) => LogMode::ServerForeground,
            None => LogMode::ServerForeground, // Default to start command
        },
        Commands::Remove { .. } => LogMode::Cli,
        Commands::Clean => LogMode::Cli,
        Commands::DevTools { .. } => LogMode::Cli,
    };

    let _guard = monitoring::init_logging(mode, verbose)?;

    let workspace_manager = Arc::new(WorkspaceManager::new_system_default()?);
    let event_bus = Arc::new(EventBus::new());
    let database = Arc::new(KuzuDatabase::new());

    // Commands that require the server to be stopped
    let requires_no_server = matches!(
        &cli.command,
        Commands::Index { .. } | Commands::Remove { .. } | Commands::Clean
    );

    if requires_no_server
        && let Some(port) = utils::is_server_running()? {
            error!(
                "Error: gkg server is running on port {port}. Stop it before running this command."
            );
            process::exit(1);
        }

    match cli.command {
        Commands::Index {
            workspace_path,
            threads,
            verbose: _,
            stats,
        } => {
            index::run(
                workspace_path,
                threads,
                stats,
                Arc::clone(&workspace_manager),
                Arc::clone(&event_bus),
                Arc::clone(&database),
            )
            .await
        }
        Commands::Server { action } => match action {
            Some(ServerCommands::Start(args)) => {
                server::start(
                    args.register_mcp,
                    args.enable_reindexing,
                    args.detached,
                    args.port,
                    args.mcp_configuration_path,
                    Arc::clone(&database),
                    Arc::clone(&workspace_manager),
                    Arc::clone(&event_bus),
                )
                .await
            }
            Some(ServerCommands::Stop) => server::stop().await,
            None => {
                // Default behavior: start with default arguments
                // FIXME: This is a temporary fix to allow the server to start with default arguments
                let args = ServerStartArgs {
                    register_mcp: None,
                    enable_reindexing: false,
                    detached: false,
                    port: None,
                    mcp_configuration_path: None,
                    verbose: false,
                };
                server::start(
                    args.register_mcp,
                    args.enable_reindexing,
                    args.detached,
                    args.port,
                    args.mcp_configuration_path,
                    Arc::clone(&database),
                    Arc::clone(&workspace_manager),
                    Arc::clone(&event_bus),
                )
                .await
            }
        },
        Commands::Remove {
            workspace,
            project,
            workspace_folder,
        } => {
            use crate::commands::remove::RemoveArgs;
            remove::run(
                Arc::clone(&workspace_manager),
                Arc::clone(&database),
                RemoveArgs {
                    workspace,
                    project,
                    workspace_folder,
                },
            )
        }
        Commands::Clean => clean::run(Arc::clone(&workspace_manager)),
        Commands::DevTools { command } => match command {
            DevToolsCommands::Query {
                project,
                query_or_file,
            } => {
                use crate::commands::query::QueryArgs;
                query::run(
                    Arc::clone(&workspace_manager),
                    Arc::clone(&database),
                    QueryArgs {
                        project,
                        query_or_file,
                    },
                )
            }
            DevToolsCommands::List {
                projects,
                workspace_folders,
                header,
            } => {
                use crate::commands::list::ListArgs;
                list::run(
                    Arc::clone(&workspace_manager),
                    ListArgs {
                        projects,
                        workspace_folders,
                        header,
                    },
                )
            }
        },
    }
}
