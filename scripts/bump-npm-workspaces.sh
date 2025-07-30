#!/bin/bash
set -e

# Get the new version from command line argument
NEW_VERSION="$1"

if [ -z "$NEW_VERSION" ]; then
    echo "❌ Error: NEW_VERSION is not provided as first argument. This script should be run by semantic-release."
    exit 1

echo "📦 Updating @gitlab-org/gkg-frontend..."
npm version "$NEW_VERSION" --workspace=@gitlab-org/gkg-frontend --git-tag-version=false
echo "✅ Updated @gitlab-org/gkg-frontend to version $NEW_VERSION"

# Update @gitlab-org/gkg
echo "📦 Updating @gitlab-org/gkg..."
npm version "$NEW_VERSION" --workspace=@gitlab-org/gkg --git-tag-version=false
echo "✅ Updated @gitlab-org/gkg to version $NEW_VERSION"
