use crate::project::file_info::FileInfo;
use anyhow::Result;
use parser_core::{
    parser::{
        GenericParser, LanguageParser, ParseResult, SupportedLanguage,
        detect_language_from_extension,
    },
    python::{
        analyzer::PythonAnalyzer, imports::PythonImportedSymbolInfo, types::PythonDefinitionInfo,
    },
    ruby::{analyzer::RubyAnalyzer, definitions::RubyDefinitionInfo},
    rules::{MatchWithNodes, RuleManager, run_rules},
};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct FileProcessor<'a> {
    pub path: String,
    pub content: &'a str,
    /// Pre-computed file extension to avoid duplicate parsing
    pub extension: String,
}

impl<'a> FileProcessor<'a> {
    /// Create a new File with the given path and content
    pub fn new(path: String, content: &'a str) -> Self {
        let extension = std::path::Path::new(&path)
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("unknown")
            .to_string();

        Self {
            path,
            content,
            extension,
        }
    }

    /// Create a new File from FileInfo with pre-computed metadata
    pub fn from_file_info(file_info: FileInfo, content: &'a str) -> Self {
        Self {
            path: file_info.path.to_string_lossy().to_string(),
            content,
            extension: file_info
                .path
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string(),
        }
    }

    /// Create a new File with empty content (for lazy loading)
    pub fn new_empty(path: String) -> Self {
        let extension = std::path::Path::new(&path)
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("unknown")
            .to_string();

        Self {
            path,
            content: "",
            extension,
        }
    }

    /// Get the file path
    pub fn path(&self) -> &str {
        &self.path
    }

    /// Get the file content
    pub fn content(&self) -> &str {
        self.content
    }

    /// Get the file extension
    pub fn extension(&self) -> &str {
        &self.extension
    }

    /// Set the file content
    pub fn set_content(&mut self, content: &'a str) {
        self.content = content;
    }

    /// Process the file and extract definitions using a language parser
    pub fn process(&self) -> Result<FileProcessingResult> {
        let start_time = Instant::now();

        // 1. Detect language using pre-computed extension (avoids duplicate parsing)
        let language = detect_language_from_extension(&self.extension)
            .map_err(|e| anyhow::anyhow!("Failed to detect language for '{}': {}", self.path, e))?;

        // Check if language is supported
        let is_supported = matches!(
            language,
            SupportedLanguage::Ruby | SupportedLanguage::Python
        );
        if !is_supported {
            return Ok(FileProcessingResult {
                file_path: self.path.clone(),
                language,
                definitions: None,
                imported_symbols: None,
                stats: ProcessingStats {
                    total_time: start_time.elapsed(),
                    parse_time: Duration::from_millis(0),
                    rules_time: Duration::from_millis(0),
                    analysis_time: Duration::from_millis(0),
                    rule_matches: 0,
                    definitions_count: 0,
                    imported_symbols_count: 0,
                },
                is_supported: false,
            });
        }

        // 2. Parse the file
        let parse_start = Instant::now();
        let parse_result = self.parse_file(language)?;
        let parse_time = parse_start.elapsed();

        // 3. Run rules to find matches
        let rules_start = Instant::now();
        let rule_manager = RuleManager::new(language);
        let matches = run_rules(&parse_result.ast, Some(&self.path), &rule_manager);
        let rules_time = rules_start.elapsed();

        // 4. Use language-specific analyzer to extract constructs
        let analysis_start = Instant::now();
        let (definitions, imports) = self.analyze_file(language, &parse_result, &matches)?;
        let analysis_time = analysis_start.elapsed();

        let matches_count = matches.len();
        let definitions_count = definitions.as_ref().map_or(0, |d| d.count());
        let imported_symbols_count = imports.as_ref().map_or(0, |i| i.count());

        Ok(FileProcessingResult {
            file_path: self.path.clone(),
            language,
            definitions,
            imported_symbols: imports,
            stats: ProcessingStats {
                total_time: start_time.elapsed(),
                parse_time,
                rules_time,
                analysis_time,
                rule_matches: matches_count,
                definitions_count,
                imported_symbols_count,
            },
            is_supported: true,
        })
    }

    fn parse_file(&self, language: SupportedLanguage) -> Result<ParseResult, anyhow::Error> {
        let parser = GenericParser::default_for_language(language);
        parser
            .parse(self.content, Some(&self.path))
            .map_err(|e| anyhow::anyhow!("Failed to parse '{}': {}", self.path, e))
    }

    fn analyze_file(
        &self,
        language: SupportedLanguage,
        parse_result: &ParseResult,
        matches: &[MatchWithNodes],
    ) -> Result<(Option<Definitions>, Option<ImportedSymbols>)> {
        match language {
            SupportedLanguage::Ruby => {
                let analyzer = RubyAnalyzer::new();
                let analysis_result = analyzer.analyze(matches, parse_result).map_err(|e| {
                    anyhow::anyhow!("Failed to analyze Ruby file '{}': {}", self.path, e)
                })?;
                Ok((Some(Definitions::Ruby(analysis_result.definitions)), None))
            }
            SupportedLanguage::Python => {
                let analyzer = PythonAnalyzer::new();
                let analysis_result = analyzer.analyze(matches, parse_result).map_err(|e| {
                    anyhow::anyhow!("Failed to analyze Python file '{}': {}", self.path, e)
                })?;
                Ok((
                    Some(Definitions::Python(analysis_result.definitions)),
                    Some(ImportedSymbols::Python(analysis_result.imports)),
                ))
            }
            _ => Ok((None, None)),
        }
    }
}

/// Enum to hold definitions based on language
#[derive(Clone, Debug)]
pub enum Definitions {
    Ruby(Vec<RubyDefinitionInfo>),
    Python(Vec<PythonDefinitionInfo>),
}

impl Definitions {
    /// Get the count of definitions regardless of type
    pub fn count(&self) -> usize {
        match self {
            Definitions::Ruby(defs) => defs.len(),
            Definitions::Python(defs) => defs.len(),
        }
    }

    /// Check if there are any definitions
    pub fn is_empty(&self) -> bool {
        self.count() == 0
    }

    pub fn iter_python(&self) -> Option<impl Iterator<Item = &PythonDefinitionInfo>> {
        match self {
            Definitions::Python(defs) => Some(defs.iter()),
            _ => None,
        }
    }

    pub fn iter_ruby(&self) -> Option<impl Iterator<Item = &RubyDefinitionInfo>> {
        match self {
            Definitions::Ruby(defs) => Some(defs.iter()),
            _ => None,
        }
    }
}

/// Enum to hold definitions based on language
#[derive(Clone, Debug)]
pub enum ImportedSymbols {
    Python(Vec<PythonImportedSymbolInfo>),
}

impl ImportedSymbols {
    /// Get the count of imported symbols regardless of type
    pub fn count(&self) -> usize {
        match self {
            ImportedSymbols::Python(imported_symbols) => imported_symbols.len(),
        }
    }

    /// Check if there are any imported symbols
    pub fn is_empty(&self) -> bool {
        self.count() == 0
    }

    pub fn iter_python(&self) -> Option<impl Iterator<Item = &PythonImportedSymbolInfo>> {
        match self {
            ImportedSymbols::Python(imported_symbols) => Some(imported_symbols.iter()),
        }
    }
}

/// Result of processing a single file using Ruby analyzer
#[derive(Clone)]
pub struct FileProcessingResult {
    /// File path
    pub file_path: String,
    /// Detected language
    pub language: SupportedLanguage,
    /// Extracted definitions
    pub definitions: Option<Definitions>,
    /// Extracted imported symbols
    pub imported_symbols: Option<ImportedSymbols>,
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
    /// Number of imported symbols extracted
    pub imported_symbols_count: usize,
}

/// Process a file from its content with pre-computed file info
pub fn process_file_info(file_info: FileInfo, content: &str) -> Result<FileProcessingResult> {
    let file = FileProcessor::from_file_info(file_info, content);
    file.process()
}

/// Process a file from its content (legacy method)
pub fn process_file_content(file_path: &str, content: &str) -> Result<FileProcessingResult> {
    let file = FileProcessor::new(file_path.to_string(), content);
    file.process()
}
