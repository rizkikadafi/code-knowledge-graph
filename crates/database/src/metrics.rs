use monitoring::metrics;

/// RAII guard that automatically increments/decrements the active database operations gauge
pub struct ActiveDatabaseOperationGuard;

impl Default for ActiveDatabaseOperationGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl ActiveDatabaseOperationGuard {
    pub fn new() -> Self {
        metrics::DATABASE_OPERATIONS_ACTIVE.inc();
        Self
    }
}

impl Drop for ActiveDatabaseOperationGuard {
    fn drop(&mut self) {
        metrics::DATABASE_OPERATIONS_ACTIVE.dec();
    }
}

/// Record a database query with duration and status
pub fn record_query(operation_type: &str, duration_seconds: f64, success: bool) {
    metrics::DATABASE_QUERY_DURATION_SECONDS
        .with_label_values(&[operation_type])
        .observe(duration_seconds);

    let status = if success { "success" } else { "error" };
    metrics::DATABASE_QUERIES_TOTAL
        .with_label_values(&[status])
        .inc();
}
