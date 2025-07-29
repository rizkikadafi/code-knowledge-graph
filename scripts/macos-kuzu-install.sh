#!/bin/bash
#set -euo pipefail

echo "--- Downloading and extracting Kuzu v${KUZU_VERSION}..."
mkdir -p /opt/kuzu
curl -L "https://github.com/kuzudb/kuzu/releases/download/v${KUZU_VERSION}/libkuzu-osx-universal.tar.gz" | tar xz -C /opt/kuzu

export KUZU_INCLUDE_DIR=/opt/kuzu
export KUZU_LIBRARY_DIR=/opt/kuzu
export KUZU_SHARED=1
