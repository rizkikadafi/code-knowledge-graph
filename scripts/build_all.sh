#!/bin/bash
set -ex

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(dirname "$SCRIPT_DIR")"
LIB_DIR="$PROJECT_ROOT/lib"
INC_DIR="$PROJECT_ROOT/include"

echo "Building for available platforms..."

# Detect current platform
PLATFORM=$(uname -s)
ARCH=$(uname -m)

cbindgen --output crates/indexer-c-bindings/c_bindings.h crates/indexer-c-bindings/

case "$PLATFORM" in
    Darwin)
        echo "Building for macOS..."
        if [ "$ARCH" = "arm64" ]; then
            echo "Building for macOS ARM64..."
            cargo build --release --target aarch64-apple-darwin
            mkdir -p "$LIB_DIR/darwin_arm64"
            cp target/aarch64-apple-darwin/release/libindexer_c_bindings.a "$LIB_DIR/darwin_arm64/"
        else
            echo "Building for macOS x86_64..."
            cargo build --release --target x86_64-apple-darwin
            mkdir -p "$LIB_DIR/darwin_amd64"
            cp target/x86_64-apple-darwin/release/libindexer_c_bindings.a "$LIB_DIR/darwin_amd64/"
        fi

        # Try to build for the other macOS architecture if available
        if [ "$ARCH" = "arm64" ] && rustup target list --installed | grep -q "x86_64-apple-darwin"; then
            echo "Building for macOS x86_64..."
            cargo build --release --target x86_64-apple-darwin
            mkdir -p "$LIB_DIR/darwin_amd64"
            cp target/x86_64-apple-darwin/release/libindexer_c_bindings.a "$LIB_DIR/darwin_amd64/"
        elif [ "$ARCH" = "x86_64" ] && rustup target list --installed | grep -q "aarch64-apple-darwin"; then
            echo "Building for macOS ARM64..."
            cargo build --release --target aarch64-apple-darwin
            mkdir -p "$LIB_DIR/darwin_arm64"
            cp target/aarch64-apple-darwin/release/libindexer_c_bindings.a "$LIB_DIR/darwin_arm64/"
        fi
        ;;
    Linux)
        echo "Building for Linux..."
        if [ "$ARCH" = "x86_64" ]; then
            echo "Building for Linux x86_64..."
            # cargo build --release --target x86_64-unknown-linux-gnu
            cargo build --release -p indexer-c-bindings -v
            mkdir -p "$LIB_DIR/linux_amd64"
            # cp target/x86_64-unknown-linux-gnu/release/libindexer_c_bindings.a "$LIB_DIR/linux_amd64/"
            cp target/release/libindexer_c_bindings.a "$LIB_DIR/linux_amd64/"
        elif [ "$ARCH" = "aarch64" ]; then
            echo "Building for Linux ARM64..."
            cargo build --release --target aarch64-unknown-linux-gnu
            mkdir -p "$LIB_DIR/linux_arm64"
            cp target/aarch64-unknown-linux-gnu/release/libindexer_c_bindings.a "$LIB_DIR/linux_arm64/"
        fi
        ;;
    *)
        echo "Building for default target..."
        # cargo build --release
        cargo build --release -p indexer-c-bindings -v
        mkdir -p "$LIB_DIR/default"
        cp target/release/libindexer_c_bindings.a "$LIB_DIR/default/"
        ;;
esac

echo "Build completed for available platforms!"
