pub mod authentication;
pub mod string_utils;

use std::sync::Arc;

pub struct Library {
    version: String,
}

impl Library {
    pub fn new() -> Self {
        // Import inside constructor
        use std::env;
        
        let version = env::var("LIB_VERSION").unwrap_or_else(|_| "1.0.0".to_string());
        Self { version }
    }
    
    pub fn version(&self) -> &str {
        &self.version
    }
    
    pub fn init(&self) {
        // Import inside method
        use std::sync::Once;
        
        static INIT: Once = Once::new();
        INIT.call_once(|| {
            println!("Library initialized version: {}", self.version);
        });
    }
}

pub fn lib_helper() {
    // Function-level scoped import
    use std::time::{SystemTime, UNIX_EPOCH};
    
    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    println!("Library helper called at: {}", timestamp);
}