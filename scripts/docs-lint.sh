#!/bin/bash
set -e

if [ -f "package.json" ]; then
    if [ "$1" = "--auto-fix" ]; then
        echo "Fixing documentation lint issues..."
        npm run lint --workspace=docs -- --write
    else
        echo "Linting documentation..."
        npm run lint --workspace=docs
    fi
else
    echo "No package.json found, skipping docs lint"
fi