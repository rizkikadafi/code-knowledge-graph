#!/bin/bash
set -e

if [ -f "package.json" ]; then
    echo "Linting frontend/docs..."
    npm run lint --workspace=docs 2>/dev/null || {
        echo "Frontend/docs lint failed or not available"
        exit 1
    }
else
    echo "No package.json found, skipping frontend lint"
fi