pub mod models;

use std::collections::HashMap;

pub struct Application {
    config: HashMap<String, String>,
}

impl Application {
    pub fn new() -> Self {
        // Scoped import inside impl
        use std::env;
        
        let mut config = HashMap::new();
        if let Ok(value) = env::var("APP_MODE") {
            config.insert("mode".to_string(), value);
        }
        
        Self { config }
    }
    
    pub fn run(&self) {
        // Another scoped import
        use std::process;
        
        println!("Application running with config: {:?}", self.config);
        if self.config.get("mode") == Some(&"debug".to_string()) {
            process::exit(0);
        }
    }
}

pub fn app_helper() {
    // Function-level import
    use std::fs;
    
    match fs::read_to_string("config.toml") {
        Ok(content) => println!("Config: {}", content),
        Err(_) => println!("No config file found"),
    }
}