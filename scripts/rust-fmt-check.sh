#!/bin/bash
set -e

echo "Checking Rust formatting..."
cargo fmt --check