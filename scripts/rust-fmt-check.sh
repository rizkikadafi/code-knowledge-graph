#!/bin/bash
set -e

if [ "$1" = "--auto-fix" ]; then
    echo "Applying Rust formatting..."
    cargo fmt
else
    echo "Checking Rust formatting..."
    cargo fmt --check
fi