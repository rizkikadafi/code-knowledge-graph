use std::collections::HashMap;
use std::sync::{Arc, Mutex};

mod app;
mod utils;

fn main() {
    // Import inside function scope
    use std::fs::File;
    use std::io::{self, Write};
    
    println!("Starting Rust knowledge graph test");
    
    let user = app::models::User::new("Alice".to_string(), 30);
    let auth = utils::authentication::Auth::new();
    
    // Test scoped import usage
    let mut file = File::create("test.txt").expect("Failed to create file");
    writeln!(file, "User: {}", user.name()).expect("Failed to write to file");
}

pub fn global_function() {
    // Another scoped import
    use std::thread;
    use std::time::Duration;
    
    thread::sleep(Duration::from_millis(100));
}

pub struct GlobalStruct {
    data: String,
}

impl GlobalStruct {
    pub fn new(data: String) -> Self {
        // Import inside impl method
        use std::env;
        
        let processed_data = env::var("TEST_VAR").unwrap_or(data);
        Self { data: processed_data }
    }
    
    pub fn process(&self) {
        // Import inside another method
        use std::path::Path;
        
        let path = Path::new(&self.data);
        println!("Processing path: {}", path.display());
    }
}