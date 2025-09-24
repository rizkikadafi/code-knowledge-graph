#!/bin/bash
set -e

if [ "$1" = "--auto-fix" ]; then
    echo "Applying Rust clippy fixes..."
    cargo clippy --all-targets --all-features --features no-frontend --fix --allow-dirty
else
    echo "Running Rust clippy..."
    cargo clippy --all-targets --all-features --features no-frontend -- -D warnings
fi