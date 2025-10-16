
use std::env;
use tracing::{error, info};



fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Initialize logging
    tracing_subscriber::fmt::init();
    let args: Vec<String> = env::args().collect();

    Ok(())
}
