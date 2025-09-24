#!/bin/bash
set -e

if [ -f "package.json" ]; then
    if [ "$1" = "--auto-fix" ]; then
        echo "Fixing frontend lint issues..."
        npm run lint --workspace=@gitlab-org/gkg-frontend 2>/dev/null || {
            echo "Frontend lint fix failed or not available"
            exit 1
        }
    else
        echo "Linting frontend..."
        npm run lint:check --workspace=@gitlab-org/gkg-frontend 2>/dev/null || {
            echo "Frontend lint check failed or not available"
            exit 1
        }
    fi
else
    echo "No package.json found, skipping frontend lint"
fi