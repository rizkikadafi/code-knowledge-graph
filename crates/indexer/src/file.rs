use log::info;
use parser_core::{
    parser::{detect_language_from_path, GenericParser, LanguageParser, SupportedLanguage},
    rules::{run_rules, RuleManager},
    ruby::{
        analyzer::RubyAnalyzer,
        definitions::DefinitionInfo,
    },
};
use anyhow::Result;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct File {
    pub path: String,
    pub content: String,
}

impl File {
    /// Create a new File with the given path and content
    pub fn new(path: String, content: String) -> Self {
        Self { path, content }
    }

    /// Create a new File with empty content (for lazy loading)
    pub fn new_empty(path: String) -> Self {
        Self {
            path,
            content: String::new(),
        }
    }

    /// Get the file path
    pub fn path(&self) -> &str {
        &self.path
    }

    /// Get the file content
    pub fn content(&self) -> &str {
        &self.content
    }

    /// Set the file content
    pub fn set_content(&mut self, content: String) {
        self.content = content;
    }

    /// Process the file and extract definitions using Ruby analyzer
    pub fn process(&self) -> Result<FileProcessingResult> {
        let start_time = Instant::now();

        // 1. Detect language
        let language = detect_language_from_path(&self.path)
            .map_err(|e| anyhow::anyhow!("Failed to detect language for '{}': {}", self.path, e))?;

        // For now, only process Ruby files
        if language != SupportedLanguage::Ruby {
            return Ok(FileProcessingResult {
                file_path: self.path.clone(),
                language,
                definitions: Vec::new(),
                stats: ProcessingStats {
                    total_time: start_time.elapsed(),
                    parse_time: Duration::from_millis(0),
                    rules_time: Duration::from_millis(0),
                    analysis_time: Duration::from_millis(0),
                    rule_matches: 0,
                    definitions_count: 0,
                },
                is_supported: false,
            });
        }

        // 2. Parse the file
        let parse_start = Instant::now();
        let parser = GenericParser::default_for_language(language);
        let parse_result = parser
            .parse(&self.content, Some(&self.path))
            .map_err(|e| anyhow::anyhow!("Failed to parse '{}': {}", self.path, e))?;
        let parse_time = parse_start.elapsed();

        // 3. Run rules to find matches
        let rules_start = Instant::now();
        let rule_manager = RuleManager::new(language);
        let matches = run_rules(&parse_result.ast, Some(&self.path), &rule_manager);
        let rules_time = rules_start.elapsed();

        // 4. Use Ruby analyzer to extract definitions
        let analysis_start = Instant::now();
        let analyzer = RubyAnalyzer::new();
        let analysis_result = analyzer
            .analyze(&matches, &parse_result)
            .map_err(|e| anyhow::anyhow!("Failed to analyze Ruby file '{}': {}", self.path, e))?;
        let analysis_time = analysis_start.elapsed();

        let total_time = start_time.elapsed();
        let definitions_count = analysis_result.definitions.len();
        
        info!("Processed file: {}", self.path);

        Ok(FileProcessingResult {
            file_path: self.path.clone(),
            language,
            definitions: analysis_result.definitions,
            stats: ProcessingStats {
                total_time,
                parse_time,
                rules_time,
                analysis_time,
                rule_matches: matches.len(),
                definitions_count,
            },
            is_supported: true,
        })
    }
}

/// Result of processing a single file using Ruby analyzer
pub struct FileProcessingResult {
    /// File path
    pub file_path: String,
    /// Detected language
    pub language: SupportedLanguage,
    /// Extracted definitions from Ruby analyzer
    pub definitions: Vec<DefinitionInfo>,
    /// Processing statistics
    pub stats: ProcessingStats,
    /// Whether this language is supported for analysis
    pub is_supported: bool,
}

/// Processing statistics
#[derive(Debug, Clone)]
pub struct ProcessingStats {
    /// Total processing time
    pub total_time: Duration,
    /// Time spent parsing
    pub parse_time: Duration,
    /// Time spent running rules
    pub rules_time: Duration,
    /// Time spent in Ruby analysis
    pub analysis_time: Duration,
    /// Number of rule matches found
    pub rule_matches: usize,
    /// Number of definitions extracted
    pub definitions_count: usize,
}

/// Process a file from its content
pub fn process_file_content(file_path: &str, content: &str) -> Result<FileProcessingResult> {
    let file = File::new(file_path.to_string(), content.to_string());
    file.process()
}
