use gitalisk_core::CoreGitaliskWorkspace;

fn main() {
    let workspace = CoreGitaliskWorkspace::new();
    // two directories up from the current directory
    let current_dir = std::env::current_dir().unwrap();
    println!("Current directory: {}", current_dir.to_str().unwrap());
    let repositories = workspace.index_repositories(current_dir.to_str().unwrap());
    println!("Indexed {} repositories", repositories.unwrap().len());
}
