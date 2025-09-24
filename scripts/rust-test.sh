#!/bin/bash
set -e

echo "Running Rust tests..."

# Run export_bindings_ test first (may fail, that's ok)
cargo test export_bindings_ 2>/dev/null || true

# Use nextest if available, otherwise fall back to regular cargo test
if command -v cargo-nextest > /dev/null 2>&1; then
    echo "Using cargo-nextest..."
    cargo nextest run --profile ci 2>/dev/null || cargo test
else
    echo "Using cargo test..."
    cargo test
fi