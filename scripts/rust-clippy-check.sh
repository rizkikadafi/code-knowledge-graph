#!/bin/bash
set -e

echo "Running Rust clippy..."
cargo clippy --all-targets --all-features --features no-frontend -- -D warnings