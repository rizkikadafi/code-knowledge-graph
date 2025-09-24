#!/bin/bash
set -e

if [ -f "package.json" ]; then
    echo "Building frontend packages..."
    npm run build --workspace=@gitlab-org/gkg-frontend 2>/dev/null || {
        echo "Frontend build failed or not available"
        exit 1
    }
else
    echo "No package.json found, skipping frontend build"
fi