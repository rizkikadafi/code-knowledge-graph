use crate::indexer::IndexingConfig;

pub struct IndexingConfigBuilder;

impl IndexingConfigBuilder {
    pub fn build(threads: usize) -> IndexingConfig {
        IndexingConfig {
            worker_threads: IndexingConfigBuilder::get_effective_threads(threads),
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
    fn test_build_with_zero_threads() {
        let config = IndexingConfigBuilder::build(0);
        
        assert_eq!(config.worker_threads, 0);
        assert_eq!(config.max_file_size, 5_000_000);
        assert_eq!(config.respect_gitignore, true);
    }
} 