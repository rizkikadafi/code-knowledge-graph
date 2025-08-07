use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub struct Auth {
    sessions: Arc<Mutex<HashMap<String, Session>>>,
}

impl Auth {
    pub fn new() -> Self {
        Self {
            sessions: Arc::new(Mutex::new(HashMap::new())),
        }
    }
    
    pub fn login(&self, username: &str, password: &str) -> Result<String, AuthError> {
        // Import inside method
        use std::time::{SystemTime, UNIX_EPOCH};
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        
        let timestamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        
        let mut hasher = DefaultHasher::new();
        username.hash(&mut hasher);
        password.hash(&mut hasher);
        timestamp.hash(&mut hasher);
        let session_id = format!("session_{}", hasher.finish());
        
        let session = Session {
            id: session_id.clone(),
            username: username.to_string(),
            created_at: timestamp,
        };
        
        let mut sessions = self.sessions.lock().map_err(|_| AuthError::LockError)?;
        sessions.insert(session_id.clone(), session);
        
        Ok(session_id)
    }
    
    pub fn logout(&self, session_id: &str) -> Result<(), AuthError> {
        // Import inside method
        use std::thread;
        use std::time::Duration;
        
        // Simulate some cleanup delay
        thread::sleep(Duration::from_millis(10));
        
        let mut sessions = self.sessions.lock().map_err(|_| AuthError::LockError)?;
        sessions.remove(session_id);
        Ok(())
    }
    
    pub fn validate_session(&self, session_id: &str) -> Result<bool, AuthError> {
        // Import inside method
        use std::time::{SystemTime, UNIX_EPOCH};
        
        let sessions = self.sessions.lock().map_err(|_| AuthError::LockError)?;
        if let Some(session) = sessions.get(session_id) {
            let current_time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
            let session_age = current_time - session.created_at;
            Ok(session_age < 3600) // 1 hour expiry
        } else {
            Ok(false)
        }
    }
}

pub struct Session {
    pub id: String,
    pub username: String,
    pub created_at: u64,
}

impl Session {
    pub fn is_expired(&self) -> bool {
        // Import inside method
        use std::time::{SystemTime, UNIX_EPOCH};
        
        let current_time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        current_time - self.created_at > 3600
    }
    
    pub fn refresh(&mut self) {
        // Import inside method
        use std::time::{SystemTime, UNIX_EPOCH};
        
        self.created_at = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    }
}

#[derive(Debug)]
pub enum AuthError {
    InvalidCredentials,
    LockError,
    SessionExpired,
}

impl std::fmt::Display for AuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Import inside trait impl
        use std::error::Error;
        
        match self {
            AuthError::InvalidCredentials => write!(f, "Invalid credentials"),
            AuthError::LockError => write!(f, "Lock error"),
            AuthError::SessionExpired => write!(f, "Session expired"),
        }
    }
}

impl std::error::Error for AuthError {}

pub fn create_test_auth() -> Auth {
    // Function-level scoped import
    use std::sync::Once;
    
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        println!("Creating test auth instance");
    });
    
    Auth::new()
}