use crate::indexer::IndexingConfig;

pub struct IndexingConfigBuilder;

impl IndexingConfigBuilder {
    pub fn build(threads: usize) -> IndexingConfig {
        IndexingConfig {
            worker_threads: IndexingConfigBuilder::get_effective_threads(threads),
            max_file_size: 5_000_000,
            respect_gitignore: true,
            small_file_threshold: 50_000, // 50KB
            batch_size: 50,               // Files per batch
            max_concurrent_batches: 4,    // Number of concurrent batches
        }
    }

    pub fn get_effective_threads(threads: usize) -> usize {
        if threads == 0 {
            num_cpus::get()
        } else {
            threads
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_with_zero_threads() {
        let config = IndexingConfigBuilder::build(0);

        assert!(config.worker_threads > 0);
        assert_eq!(config.max_file_size, 5_000_000);
        assert!(config.respect_gitignore);
        assert_eq!(config.small_file_threshold, 50_000);
        assert_eq!(config.batch_size, 50);
        assert_eq!(config.max_concurrent_batches, 4);
    }
}
