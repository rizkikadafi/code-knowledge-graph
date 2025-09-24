#!/bin/bash
set -e

if [ -f "package.json" ]; then
    echo "Linting documentation..."
    npm run lint --workspace=docs
else
    echo "No package.json found, skipping docs lint"
fi