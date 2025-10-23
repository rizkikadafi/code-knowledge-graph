use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Statistics calculated from benchmark results
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchmarkStatistics {
    pub name: String,
    pub query: String,
    pub runs: usize,
    pub successes: usize,
    pub failures: usize,
    pub rows_min: usize,
    pub rows_max: usize,
    pub min_ms: f64,
    pub max_ms: f64,
    pub avg_ms: f64,
    pub p50_ms: f64,
    pub p95_ms: f64,
}

impl BenchmarkStatistics {
    /// Calculate statistics from durations and row counts
    pub fn from_measurements(
        name: String,
        query: String,
        durations: &[Duration],
        row_counts: &[usize],
        successes: usize,
        failures: usize,
    ) -> Self {
        let runs = durations.len();

        // Calculate duration statistics
        let mut sorted_durations = durations.to_vec();
        sorted_durations.sort();

        let min_ms = sorted_durations
            .first()
            .map(|d| d.as_secs_f64() * 1000.0)
            .unwrap_or(0.0);
        let max_ms = sorted_durations
            .last()
            .map(|d| d.as_secs_f64() * 1000.0)
            .unwrap_or(0.0);
        let avg_ms = if runs > 0 {
            sorted_durations
                .iter()
                .map(|d| d.as_secs_f64())
                .sum::<f64>()
                * 1000.0
                / runs as f64
        } else {
            0.0
        };

        let p50_ms = Self::percentile(&sorted_durations, 50.0);
        let p95_ms = Self::percentile(&sorted_durations, 95.0);

        // Calculate row count statistics
        let rows_min = *row_counts.iter().min().unwrap_or(&0);
        let rows_max = *row_counts.iter().max().unwrap_or(&0);

        Self {
            name,
            query,
            runs,
            successes,
            failures,
            rows_min,
            rows_max,
            min_ms,
            max_ms,
            avg_ms,
            p50_ms,
            p95_ms,
        }
    }

    /// Calculate percentile from sorted durations
    fn percentile(sorted_durations: &[Duration], percentile: f64) -> f64 {
        if sorted_durations.is_empty() {
            return 0.0;
        }

        let index = (percentile / 100.0 * (sorted_durations.len() - 1) as f64).round() as usize;
        sorted_durations[index].as_secs_f64() * 1000.0
    }

    /// Format as CSV row
    pub fn to_csv_row(&self, database: &str) -> String {
        format!(
            "{},{},{},{},{},{},{},{},{:.3},{:.3},{:.3},{:.3},{:.3}",
            database,
            Self::escape_csv(&self.name),
            Self::escape_csv(&self.query.replace('\n', " ")),
            self.runs,
            self.successes,
            self.failures,
            self.rows_min,
            self.rows_max,
            self.min_ms,
            self.p50_ms,
            self.avg_ms,
            self.p95_ms,
            self.max_ms
        )
    }

    /// Escape CSV field (wrap in quotes if contains comma or quote)
    fn escape_csv(s: &str) -> String {
        if s.contains(',') || s.contains('"') || s.contains('\n') {
            format!("\"{}\"", s.replace('"', "\"\""))
        } else {
            s.to_string()
        }
    }

    /// CSV header
    pub fn csv_header() -> &'static str {
        "database,name,query,runs,successes,failures,rows_min,rows_max,min_ms,p50_ms,avg_ms,p95_ms,max_ms"
    }
}

/// Results aggregator for multiple benchmarks
pub struct BenchmarkResultsAggregator {
    stats: Vec<BenchmarkStatistics>,
}

impl BenchmarkResultsAggregator {
    pub fn new() -> Self {
        Self { stats: Vec::new() }
    }

    pub fn add(&mut self, stat: BenchmarkStatistics) {
        self.stats.push(stat);
    }

    pub fn stats(&self) -> &[BenchmarkStatistics] {
        &self.stats
    }

    /// Write results to CSV file
    pub fn write_to_csv(&self, path: &str, database: &str) -> std::io::Result<()> {
        use std::fs::File;
        use std::io::Write;

        let mut file = File::create(path)?;

        // Write header
        writeln!(file, "{}", BenchmarkStatistics::csv_header())?;

        // Write data rows
        for stat in &self.stats {
            writeln!(file, "{}", stat.to_csv_row(database))?;
        }

        Ok(())
    }

    /// Append results to existing CSV file
    pub fn append_to_csv(&self, path: &str, database: &str) -> std::io::Result<()> {
        use std::fs::OpenOptions;
        use std::io::Write;

        let mut file = OpenOptions::new().create(true).append(true).open(path)?;

        // Write data rows
        for stat in &self.stats {
            writeln!(file, "{}", stat.to_csv_row(database))?;
        }

        Ok(())
    }

    /// Print summary to stdout
    pub fn print_summary(&self, database: &str) {
        println!("\n=== {} Benchmark Results ===", database);
        println!("{}", BenchmarkStatistics::csv_header());

        for stat in &self.stats {
            println!("{}", stat.to_csv_row(database));
        }

        println!("\nTotal queries: {}", self.stats.len());
        let total_runs: usize = self.stats.iter().map(|s| s.runs).sum();
        let total_successes: usize = self.stats.iter().map(|s| s.successes).sum();
        let total_failures: usize = self.stats.iter().map(|s| s.failures).sum();
        println!("Total runs: {}", total_runs);
        println!("Total successes: {}", total_successes);
        println!("Total failures: {}", total_failures);
    }

    /// Write results to JSON file
    pub fn write_to_json<T>(
        &self,
        path: &str,
        database: &str,
        import_metrics: &T,
        kuzu_results: Option<&Self>,
    ) -> std::io::Result<()>
    where
        T: serde::Serialize,
    {
        use std::fs::File;

        #[derive(Serialize)]
        struct JsonOutput<'a, T> {
            database: &'a str,
            import_metrics: &'a T,
            query_results: &'a [BenchmarkStatistics],
            kuzu_query_results: Option<&'a [BenchmarkStatistics]>,
        }

        let output = JsonOutput {
            database,
            import_metrics,
            query_results: &self.stats,
            kuzu_query_results: kuzu_results.map(|r| r.stats()),
        };

        let file = File::create(path)?;
        serde_json::to_writer_pretty(file, &output)
            .map_err(|e| std::io::Error::other(e))?;

        Ok(())
    }

    /// Write results to Markdown file
    pub fn write_to_markdown<T>(
        &self,
        path: &str,
        database: &str,
        import_metrics: &T,
        kuzu_results: Option<&Self>,
    ) -> std::io::Result<()>
    where
        T: MarkdownFormattable,
    {
        use std::fs::File;
        use std::io::Write;

        let mut file = File::create(path)?;

        // Title
        writeln!(file, "# Benchmark Results - {}", database.to_uppercase())?;
        writeln!(file)?;

        // Import Metrics Section
        writeln!(file, "## Dataset Configuration and Import Metrics")?;
        writeln!(file)?;
        import_metrics.write_markdown_table(&mut file)?;
        writeln!(file)?;

        // Query Results Section
        writeln!(file, "## Benchmark Results - Individual Queries")?;
        writeln!(file)?;
        writeln!(
            file,
            "| Query | Average Latency (ms) | p95 Latency (ms) | Throughput (queries/s) | Description | Cypher Query |"
        )?;
        writeln!(
            file,
            "|-------|----------------------|------------------|------------------------|-------------|--------------|"
        )?;

        for stat in &self.stats {
            let throughput = if stat.avg_ms > 0.0 {
                1000.0 / stat.avg_ms
            } else {
                0.0
            };
            let query_escaped = stat.query.replace('\n', " ").replace('|', "\\|");
            writeln!(
                file,
                "| {} | {:.2} | {:.2} | {:.2} | {} | `{}` |",
                stat.name, stat.avg_ms, stat.p95_ms, throughput, stat.name, query_escaped
            )?;
        }

        // Kuzu Results if available
        if let Some(kuzu) = kuzu_results {
            writeln!(file)?;
            writeln!(file, "## Kuzu Comparison Results")?;
            writeln!(file)?;
            writeln!(
                file,
                "| Query | Average Latency (ms) | p95 Latency (ms) | Throughput (queries/s) |"
            )?;
            writeln!(
                file,
                "|-------|----------------------|------------------|------------------------|"
            )?;

            for stat in kuzu.stats() {
                let throughput = if stat.avg_ms > 0.0 {
                    1000.0 / stat.avg_ms
                } else {
                    0.0
                };
                writeln!(
                    file,
                    "| {} | {:.2} | {:.2} | {:.2} |",
                    stat.name, stat.avg_ms, stat.p95_ms, throughput
                )?;
            }
        }

        Ok(())
    }
}

/// Trait for types that can be formatted as Markdown tables
pub trait MarkdownFormattable {
    fn write_markdown_table(&self, writer: &mut dyn std::io::Write) -> std::io::Result<()>;
}

impl Default for BenchmarkResultsAggregator {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_statistics_calculation() {
        let durations = vec![
            Duration::from_millis(10),
            Duration::from_millis(20),
            Duration::from_millis(30),
            Duration::from_millis(40),
            Duration::from_millis(50),
        ];
        let row_counts = vec![100, 100, 100, 100, 100];

        let stats = BenchmarkStatistics::from_measurements(
            "Test Query".to_string(),
            "MATCH (n) RETURN n".to_string(),
            &durations,
            &row_counts,
            5,
            0,
        );

        assert_eq!(stats.runs, 5);
        assert_eq!(stats.successes, 5);
        assert_eq!(stats.failures, 0);
        assert_eq!(stats.rows_min, 100);
        assert_eq!(stats.rows_max, 100);
        assert_eq!(stats.min_ms, 10.0);
        assert_eq!(stats.max_ms, 50.0);
        assert_eq!(stats.avg_ms, 30.0);
        assert_eq!(stats.p50_ms, 30.0);
    }

    #[test]
    fn test_csv_escaping() {
        let stats = BenchmarkStatistics {
            name: "Test, Query".to_string(),
            query: "MATCH (n) WHERE n.name = \"test\" RETURN n".to_string(),
            runs: 1,
            successes: 1,
            failures: 0,
            rows_min: 0,
            rows_max: 0,
            min_ms: 1.0,
            max_ms: 1.0,
            avg_ms: 1.0,
            p50_ms: 1.0,
            p95_ms: 1.0,
        };

        let csv_row = stats.to_csv_row("test_db");
        assert!(csv_row.contains("\"Test, Query\""));
    }
}
