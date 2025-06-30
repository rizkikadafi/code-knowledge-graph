use crate::WORKSPACE_MANAGER;
use notify::{Config, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::time::Duration;
// use crate::difftree::{DebounceBuffer, DiffTree, FileChange, ChangeType, ItemType, DirectoryOperationType, process_diff_tree};

fn create_temp_test_dir(prefix: &str) -> PathBuf {
    let mut temp_path = std::env::temp_dir();
    temp_path.push(format!("http-server-test-{}-{}", prefix, std::process::id()));
    temp_path.push(format!("{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    
    std::fs::create_dir_all(&temp_path).expect("Failed to create temp directory");
    temp_path
}

fn init_test_workspace_with_repo(workspace_path: &Path, repo_name: &str) -> PathBuf {
    let repo_path = workspace_path.join(repo_name);

    // Initialize a new git repo
    fs::create_dir_all(&repo_path).unwrap();
    Command::new("git")
        .args(["init"])
        .current_dir(&repo_path)
        .output()
        .unwrap();

    // Configure git author for this repository
    Command::new("git")
        .args(["config", "--local", "user.name", "test-gl-user"])
        .current_dir(&repo_path)
        .output()
        .unwrap();

    Command::new("git")
        .args(["config", "--local", "user.email", "test-gl-user@gitlab.com"])
        .current_dir(&repo_path)
        .output()
        .unwrap();

    // Copy fixture files from the existing fixtures directory
    let fixtures_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("fixtures/test-repo");

    println!("fixtures_path: {fixtures_path:?}");

    copy_dir_all(&fixtures_path, &repo_path).expect("Failed to copy fixture files");

    // Run git add .
    Command::new("git")
        .args(["add", "."])
        .current_dir(&repo_path)
        .output()
        .unwrap();

    // Run git commit
    Command::new("git")
        .args(["commit", "-m", "Initial commit"])
        .current_dir(&repo_path)
        .output()
        .unwrap();

    repo_path
}

pub fn modify_test_repo(workspace_path: &Path, repo_name: &str) -> Result<(), std::io::Error> {
    let repo_path = workspace_path.join(repo_name);

    // 1. Modify existing file - add whitespace and a new method
    let base_model_path = repo_path.join("app/models/base_model.rb");
    let content = std::fs::read_to_string(&base_model_path)?;

    // Insert the new method after the existing class methods (after self.create)
    let modified_content = content.replace(
        "  def self.create(attributes)\n    instance = new(attributes)\n    instance.save\n    instance\n  end",
        "  def self.create(attributes)\n    instance = new(attributes)\n    instance.save\n    instance\n  end\n\n  def self.find_by_attributes(attrs)\n    where(attrs)\n  end"
    );

    // Add some whitespace at the top
    let modified_content = format!("\n\n{modified_content}");
    std::fs::write(&base_model_path, modified_content)?;

    // 2. Add a new utility file
    let utils_path = repo_path.join("app/utils/string_utils.rb");
    std::fs::create_dir_all(utils_path.parent().unwrap())?;
    let utils_content = r#"module StringUtils
  def self.sanitize(str)
    str.strip.downcase
  end

  def self.titleize(str)
    str.split(' ').map(&:capitalize).join(' ')
  end
end"#;
    std::fs::write(utils_path, utils_content)?;

    // 3. Modify another existing file to use the new utils
    let user_model_path = repo_path.join("app/models/user_model.rb");
    let user_content = std::fs::read_to_string(&user_model_path)?;
    let modified_user_content = format!(
        "require_relative '../utils/string_utils'\n\n{user_content}\n  # Add name formatting\n  def format_name\n    StringUtils.titleize(name)\n  end"
    );
    std::fs::write(user_model_path, modified_user_content)?;

    //4. Delete a method
    let base_model_content = std::fs::read_to_string(&base_model_path)?;
    let modified_base_model = base_model_content.replace(
        r#"  def to_h
    instance_variables.each_with_object({}) do |var, hash|
      key = var.to_s.delete('@').to_sym
      hash[key] = instance_variable_get(var)
    end
  end

"#,
        "",
    );
    std::fs::write(&base_model_path, modified_base_model)?;

    Ok(())
}

/// Recursively copy a directory and all its contents
fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    if !dst.exists() {
        fs::create_dir_all(dst)?;
    }

    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());

        if src_path.is_dir() {
            copy_dir_all(&src_path, &dst_path)?;
        } else {
            fs::copy(&src_path, &dst_path)?;
        }
    }

    Ok(())
}

fn create_test_file_watcher() -> (RecommendedWatcher, mpsc::Receiver<Result<notify::Event, notify::Error>>) {
    let (tx, rx) = mpsc::channel();
    
    let watcher = RecommendedWatcher::new(
        move |result: Result<notify::Event, notify::Error>| {
            if let Err(e) = tx.send(result) {
                eprintln!("Failed to send file system event: {}", e);
            }
        },
        Config::default().with_poll_interval(Duration::from_millis(100)), // Faster polling for tests
    ).expect("Failed to create file watcher");

    (watcher, rx)
}


// #[test]
// fn very_simple_file_watcher_test() {
//     println!("\n🧪 === FILE WATCHER TEST ===");
    
//     // Create temporary directory and test repo
//     let workspace_path = create_temp_test_dir("file-watcher-test");
    
//     println!("📁 Creating test workspace at: {:?}", workspace_path);
//     let repo_path = init_test_workspace_with_repo(&workspace_path, "test-repo");
    
//     // Register the workspace with our workspace manager
//     println!("📝 Registering workspace with workspace manager...");
//     let discovery_result = WORKSPACE_MANAGER
//         .register_workspace_folder(&repo_path)
//         .expect("Failed to register workspace");
    
//     // println!("✅ Workspace registered: {}", discovery_result.workspace_folder_path);
//     println!("Found {} projects with {} files and {} repositories", 
//              discovery_result.projects_found.len(),
//              discovery_result.total_files,
//              discovery_result.total_repositories);
    
    
//     start_file_watcher_thread();
//     // // // Make changes to the repository
//     // modify_test_repo(&workspace_path, "test-repo")
//     //     .expect("Failed to modify test repo");  

//     // std::thread::sleep(Duration::from_millis(10000));
    
//     println!("\n🎯 File watcher test completed!");
// }

#[test]
fn test_file_watcher_detects_changes() {
    println!("\n🧪 === FILE WATCHER TEST ===");
    
    // Create temporary directory and test repo
    let workspace_path = create_temp_test_dir("file-watcher-test");
    
    println!("📁 Creating test workspace at: {:?}", workspace_path);
    let repo_path = init_test_workspace_with_repo(&workspace_path, "test-repo");
    
    // Register the workspace with our workspace manager
    println!("📝 Registering workspace with workspace manager...");
    let discovery_result = WORKSPACE_MANAGER
        .register_workspace_folder(&repo_path)
        .expect("Failed to register workspace");
    
    println!("✅ Workspace registered: {}", discovery_result.workspace_folder_path);
    println!("📊 Found {} projects with {} files and {} repositories", 
             discovery_result.projects_found.len(),
             discovery_result.total_files,
             discovery_result.total_repositories);
    
    // Create our own file watcher for testing (separate from the server's watcher)
    // let (mut watcher, rx) = create_test_file_watcher();
    
    // Watch the test repository
    // println!("👀 Starting file watcher on: {:?}", repo_path);
    // watcher.watch(&repo_path, RecursiveMode::Recursive)
    //     .expect("Failed to start watching repository");
    
    // // Wait a moment for the watcher to initialize
    // std::thread::sleep(Duration::from_millis(200));
    
    // println!("\n🔧 Making changes to test repository...");
    
    // // Make changes to the repository
    // modify_test_repo(&workspace_path, "test-repo")
    //     .expect("Failed to modify test repo");
    
    // println!("✅ Repository modifications completed");
    
    // // Collect file change events for a few seconds
    // println!("\n👂 Listening for file change events...");
    // let start_time = std::time::Instant::now();
    // let timeout = Duration::from_secs(5);
    
    // start_file_watcher_thread();

    // // // Make changes to the repository
    // modify_test_repo(&workspace_path, "test-repo")
    //     .expect("Failed to modify test repo");  

    std::thread::sleep(Duration::from_millis(10000));
    // println!("\n📊 === FILE WATCHER TEST RESULTS ===");
    // println!("Total file changes detected: {}", detected_changes.len());
    
    // for change in &detected_changes {
    //     println!("  📄 {}", change);
    // }
    
    // // Print summary of expected changes
    // println!("\n📋 Expected changes based on modify_test_repo():");
    // println!("  1. MODIFY: app/models/base_model.rb (added method + whitespace + removed method)");
    // println!("  2. CREATE: app/utils/string_utils.rb (new file)");
    // println!("  3. MODIFY: app/models/user_model.rb (added import + method)");
    
    // if detected_changes.is_empty() {
    //     println!("⚠️  No changes detected - this might indicate an issue with the file watcher");
    // } else {
    //     println!("✅ File watcher is working - detected {} changes", detected_changes.len());
    // }
    
    // // Test that the workspace manager can still see the registered workspace
    // let workspaces = WORKSPACE_MANAGER.list_workspace_folders();
    // println!("\n📁 Registered workspaces after test: {}", workspaces.len());
    // for workspace in workspaces {
    //     if workspace.workspace_folder_path.contains("test-repo") {
    //         println!("  ✅ Test workspace still registered: {}", workspace.workspace_folder_path);
    //     }
    // }
    
    println!("\n🎯 File watcher test completed!");
}

#[test]
fn test_multiple_file_changes() {
    println!("\n🧪 === MULTIPLE FILE CHANGES TEST ===");
    
    // Create temporary directory and test repo
    let workspace_path = create_temp_test_dir("multi-change-test");
    
    let repo_path = init_test_workspace_with_repo(&workspace_path, "multi-change-repo");
    
    // Register workspace
    WORKSPACE_MANAGER
        .register_workspace_folder(&repo_path)
        .expect("Failed to register workspace");
    
    // Create file watcher
    let (mut watcher, rx) = create_test_file_watcher();
    watcher.watch(&repo_path, RecursiveMode::Recursive)
        .expect("Failed to start watching repository");
    
    std::thread::sleep(Duration::from_millis(200));
    
    println!("🔧 Making multiple individual file changes...");
    
    // Make individual changes with delays to see separate events
    let changes: Vec<(&str, Box<dyn Fn()>)> = vec![
        ("Create new config file", Box::new({
            let repo_path = repo_path.clone();
            move || {
                let config_path = repo_path.join("config.rb");
                std::fs::write(config_path, "# New config file\nmodule Config\nend").unwrap();
            }
        })),
        ("Modify existing file 1", Box::new({
            let repo_path = repo_path.clone();
            move || {
                let base_model_path = repo_path.join("app/models/base_model.rb");
                let content = std::fs::read_to_string(&base_model_path).unwrap();
                std::fs::write(base_model_path, format!("{}\n# Added comment", content)).unwrap();
            }
        })),
        ("Create another new file", Box::new({
            let repo_path = repo_path.clone();
            move || {
                let helper_path = repo_path.join("lib/helper.rb");
                std::fs::write(helper_path, "# Helper module\nmodule Helper\n  def self.help\n    'helping'\n  end\nend").unwrap();
            }
        })),
        ("Modify existing file 2", Box::new({
            let repo_path = repo_path.clone();
            move || {
                let user_model_path = repo_path.join("app/models/user_model.rb");
                let content = std::fs::read_to_string(&user_model_path).unwrap();
                std::fs::write(user_model_path, format!("{}\n  # Another added method\n  def updated_at\n    Time.now\n  end", content)).unwrap();
            }
        })),
    ];
    
    let mut all_detected_changes = Vec::new();
    
    for (description, change_fn) in changes {
        println!("  📝 {}", description);
        change_fn();
        
        // Wait a bit and collect events for this change
        std::thread::sleep(Duration::from_millis(300));
        
        let mut change_events = Vec::new();
        let change_start = std::time::Instant::now();
        
        while change_start.elapsed() < Duration::from_millis(500) {
            match rx.try_recv() {
                Ok(Ok(event)) => {
                    for path in &event.paths {
                        if let Some(extension) = path.extension() {
                            let ext = extension.to_string_lossy().to_lowercase();
                            if matches!(ext.as_str(), "rb") {
                                let relative_path = path.strip_prefix(&repo_path)
                                    .unwrap_or(path)
                                    .display()
                                    .to_string();
                                
                                let event_type = match event.kind {
                                    EventKind::Create(_) => "CREATE",
                                    EventKind::Modify(_) => "MODIFY",
                                    EventKind::Remove(_) => "REMOVE",
                                    _ => "OTHER",
                                };
                                
                                let change_info = format!("{}: {}", event_type, relative_path);
                                change_events.push(change_info.clone());
                                println!("    👀 Detected: {}", change_info);
                            }
                        }
                    }
                }
                Ok(Err(e)) => {
                    println!("    ❌ Error: {}", e);
                }
                Err(_) => {
                    // No more events for now
                    break;
                }
            }
        }
        
        all_detected_changes.extend(change_events);
    }
    
    println!("\n📊 === MULTIPLE CHANGES TEST RESULTS ===");
    println!("Total changes detected: {}", all_detected_changes.len());
    
    for change in &all_detected_changes {
        println!("  📄 {}", change);
    }
    
    println!("\n✅ Multiple file changes test completed!");
}


