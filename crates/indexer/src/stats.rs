use std::sync::atomic::{AtomicUsize, Ordering};

/// Statistics tracking for the indexing process
#[derive(Debug)]
pub struct IndexingStats {
    files_discovered: AtomicUsize,
    files_processed: AtomicUsize,
    files_skipped: AtomicUsize,
    files_errored: AtomicUsize,
    repositories_processed: AtomicUsize,
    repositories_errored: AtomicUsize,
    definitions_found: AtomicUsize,
    references_found: AtomicUsize,
}

impl IndexingStats {
    pub fn new() -> Self {
        Self {
            files_discovered: AtomicUsize::new(0),
            files_processed: AtomicUsize::new(0),
            files_skipped: AtomicUsize::new(0),
            files_errored: AtomicUsize::new(0),
            repositories_processed: AtomicUsize::new(0),
            repositories_errored: AtomicUsize::new(0),
            definitions_found: AtomicUsize::new(0),
            references_found: AtomicUsize::new(0),
        }
    }

    // File statistics
    pub fn increment_files_discovered(&self) {
        self.files_discovered.fetch_add(1, Ordering::Relaxed);
    }

    pub fn increment_files_processed(&self) {
        self.files_processed.fetch_add(1, Ordering::Relaxed);
    }

    pub fn increment_files_skipped(&self) {
        self.files_skipped.fetch_add(1, Ordering::Relaxed);
    }

    pub fn increment_files_errored(&self) {
        self.files_errored.fetch_add(1, Ordering::Relaxed);
    }

    // Repository statistics
    pub fn increment_repositories_processed(&self) {
        self.repositories_processed.fetch_add(1, Ordering::Relaxed);
    }

    pub fn increment_repository_errors(&self) {
        self.repositories_errored.fetch_add(1, Ordering::Relaxed);
    }

    // Code entity statistics
    pub fn add_definitions(&self, count: usize) {
        self.definitions_found.fetch_add(count, Ordering::Relaxed);
    }

    pub fn add_references(&self, count: usize) {
        self.references_found.fetch_add(count, Ordering::Relaxed);
    }

    // Getters
    pub fn files_discovered(&self) -> usize {
        self.files_discovered.load(Ordering::Relaxed)
    }

    pub fn files_processed(&self) -> usize {
        self.files_processed.load(Ordering::Relaxed)
    }

    pub fn files_skipped(&self) -> usize {
        self.files_skipped.load(Ordering::Relaxed)
    }

    pub fn files_errored(&self) -> usize {
        self.files_errored.load(Ordering::Relaxed)
    }

    pub fn repositories_processed(&self) -> usize {
        self.repositories_processed.load(Ordering::Relaxed)
    }

    pub fn repositories_errored(&self) -> usize {
        self.repositories_errored.load(Ordering::Relaxed)
    }

    pub fn definitions_found(&self) -> usize {
        self.definitions_found.load(Ordering::Relaxed)
    }

    pub fn references_found(&self) -> usize {
        self.references_found.load(Ordering::Relaxed)
    }
}

impl Default for IndexingStats {
    fn default() -> Self {
        Self::new()
    }
} 