# Simple optimized Rust builder image for GitLab CI
FROM rust:1.87.0-bookworm

# Install essential build tools
RUN apt-get update && apt-get install -y \
    build-essential \
    cmake \
    pkg-config \
    libssl-dev \
    clang \
    lld \
    curl \
    git \
    && rm -rf /var/lib/apt/lists/*

# Configure fast linker
ENV RUSTFLAGS="-C linker=clang -C link-arg=-fuse-ld=lld"

# Use all CPU cores
ENV CARGO_BUILD_JOBS=0

# Disable incremental compilation for CI
ENV CARGO_INCREMENTAL=0

WORKDIR /workspace 