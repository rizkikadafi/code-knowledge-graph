use std::fmt;

pub struct User {
    name: String,
    age: u32,
}

impl User {
    pub fn new(name: String, age: u32) -> Self {
        // Import inside constructor
        use std::cmp;
        
        let validated_age = cmp::max(0, age as i32) as u32;
        Self { name, age: validated_age }
    }
    
    pub fn name(&self) -> &str {
        &self.name
    }
    
    pub fn age(&self) -> u32 {
        self.age
    }
    
    pub fn validate(&self) -> bool {
        // Import inside method
        use std::collections::HashSet;
        
        let valid_names: HashSet<&str> = ["Alice", "Bob", "Charlie"].iter().cloned().collect();
        valid_names.contains(self.name.as_str()) && self.age > 0
    }
    
    pub fn serialize(&self) -> String {
        // Import inside method
        use std::convert::TryInto;
        
        let age_bytes: [u8; 4] = self.age.to_be_bytes();
        format!("{}:{}", self.name, age_bytes.len())
    }
}

impl fmt::Display for User {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Import inside trait impl method
        use std::borrow::Cow;
        
        let name_cow: Cow<str> = Cow::Borrowed(&self.name);
        write!(f, "User({}, {})", name_cow, self.age)
    }
}

impl fmt::Debug for User {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Another scoped import in trait impl
        use std::mem;
        
        let size = mem::size_of::<Self>();
        f.debug_struct("User")
            .field("name", &self.name)
            .field("age", &self.age)
            .field("size", &size)
            .finish()
    }
}

pub struct UserManager {
    users: Vec<User>,
}

impl UserManager {
    pub fn new() -> Self {
        Self { users: Vec::new() }
    }
    
    pub fn add_user(&mut self, user: User) {
        // Import inside method
        use std::collections::HashMap;
        
        // Simulate some validation using HashMap
        let mut validation_cache: HashMap<String, bool> = HashMap::new();
        let is_valid = validation_cache.entry(user.name().to_string()).or_insert(true);
        
        if *is_valid {
            self.users.push(user);
        }
    }
    
    pub fn find_user(&self, name: &str) -> Option<&User> {
        // Import inside method
        use std::iter;
        
        self.users.iter().find(|user| user.name() == name)
    }
}