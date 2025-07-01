use crate::indexer::IndexingConfig;

pub struct IndexingConfigBuilder;

impl IndexingConfigBuilder {
    pub fn build(threads: usize) -> IndexingConfig {
        IndexingConfig {
            worker_threads: threads,
            max_file_size: 5_000_000,
            respect_gitignore: true,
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
    fn test_build_with_specified_threads() {
        let config = IndexingConfigBuilder::build(8);
        
        assert_eq!(config.worker_threads, 8);
        assert_eq!(config.max_file_size, 5_000_000);
        assert_eq!(config.respect_gitignore, true);
    }

    #[test]
    fn test_build_with_zero_threads() {
        let config = IndexingConfigBuilder::build(0);
        
        assert_eq!(config.worker_threads, 0);
        assert_eq!(config.max_file_size, 5_000_000);
        assert_eq!(config.respect_gitignore, true);
    }

    #[test]
    fn test_build_with_large_thread_count() {
        let config = IndexingConfigBuilder::build(64);
        
        assert_eq!(config.worker_threads, 64);
        assert_eq!(config.max_file_size, 5_000_000);
        assert_eq!(config.respect_gitignore, true);
    }

    #[test]
    fn test_get_effective_threads_specified() {
        assert_eq!(IndexingConfigBuilder::get_effective_threads(4), 4);
        assert_eq!(IndexingConfigBuilder::get_effective_threads(16), 16);
        assert_eq!(IndexingConfigBuilder::get_effective_threads(1), 1);
    }

    #[test]
    fn test_get_effective_threads_zero_uses_cpu_count() {
        let effective_threads = IndexingConfigBuilder::get_effective_threads(0);
        let cpu_count = num_cpus::get();
        
        assert_eq!(effective_threads, cpu_count);
        assert!(cpu_count > 0); // Sanity check that num_cpus returns something reasonable
    }

    #[test]
    fn test_config_consistency() {
        // Test that the config values are consistent across multiple calls
        let config1 = IndexingConfigBuilder::build(4);
        let config2 = IndexingConfigBuilder::build(4);
        
        assert_eq!(config1.worker_threads, config2.worker_threads);
        assert_eq!(config1.max_file_size, config2.max_file_size);
        assert_eq!(config1.respect_gitignore, config2.respect_gitignore);
    }

    #[test]
    fn test_different_thread_counts() {
        let config1 = IndexingConfigBuilder::build(1);
        let config2 = IndexingConfigBuilder::build(8);
        let config3 = IndexingConfigBuilder::build(32);
        
        assert_eq!(config1.worker_threads, 1);
        assert_eq!(config2.worker_threads, 8);
        assert_eq!(config3.worker_threads, 32);
        
        // Other settings should remain the same
        assert_eq!(config1.max_file_size, config2.max_file_size);
        assert_eq!(config2.max_file_size, config3.max_file_size);
        assert_eq!(config1.respect_gitignore, config2.respect_gitignore);
        assert_eq!(config2.respect_gitignore, config3.respect_gitignore);
    }
} 