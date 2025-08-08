use std::path::Path;

use tokio::fs::File;
use tokio::io::AsyncReadExt;

#[derive(Debug)]
pub enum ProcessingError {
    Skipped(String, String), // file_path, reason
    Error(String, String),   // file_path, error_message
}

/// Read a text file efficiently with early binary sniffing and size checks.
///
/// - Avoids double stat/read by opening the file once and inspecting metadata from the handle
/// - Reads a small prefix to detect binary/non-UTF8 content before reading the whole file
pub async fn read_text_file(
    full_path: &Path,
    max_file_size: usize,
) -> Result<String, ProcessingError> {
    let file_path = full_path.to_string_lossy().to_string();

    // Open file and inspect metadata from the handle
    let mut file = File::open(full_path).await.map_err(|e| {
        ProcessingError::Error(file_path.clone(), format!("Failed to open file: {e}"))
    })?;

    let metadata = file.metadata().await.map_err(|e| {
        ProcessingError::Error(file_path.clone(), format!("Failed to read metadata: {e}"))
    })?;

    let file_len = metadata.len() as usize;
    if file_len > max_file_size {
        return Err(ProcessingError::Skipped(
            file_path,
            format!("File too large: {} bytes", metadata.len()),
        ));
    }

    if file_len == 0 {
        return Ok(String::new());
    }

    // Read a small prefix first to sniff for binary/non-UTF8 content
    let preview_len = std::cmp::min(8192usize, file_len);
    let mut prefix = vec![0u8; preview_len];
    let n = file.read(&mut prefix).await.map_err(|e| {
        ProcessingError::Error(file_path.clone(), format!("Failed to read prefix: {e}"))
    })?;

    if is_binary_prefix(&prefix[..n]) {
        return Err(ProcessingError::Skipped(
            file_path,
            "Binary-like content detected".to_string(),
        ));
    }

    // Read the remainder of the file into a buffer, preserving the prefix
    let mut bytes = Vec::with_capacity(file_len);
    bytes.extend_from_slice(&prefix[..n]);
    file.read_to_end(&mut bytes).await.map_err(|e| {
        ProcessingError::Error(file_path.clone(), format!("Failed to read file: {e}"))
    })?;

    // Validate UTF-8; skip if not valid text
    match String::from_utf8(bytes) {
        Ok(s) => Ok(s),
        Err(_) => Err(ProcessingError::Skipped(
            file_path,
            "Non-UTF-8 content".to_string(),
        )),
    }
}

fn is_binary_prefix(prefix: &[u8]) -> bool {
    // Simple heuristics: any NUL byte or invalid UTF-8 in the prefix
    if prefix.contains(&0) {
        return true;
    }
    std::str::from_utf8(prefix).is_err()
}
