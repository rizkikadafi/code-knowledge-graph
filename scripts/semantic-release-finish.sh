#!/bin/bash
set -e

NEW_VERSION="$1"

if [ -z "$NEW_VERSION" ]; then
    echo "❌ Error: NEW_VERSION is not provided as first argument. This script should be run by semantic-release."
    exit 1
fi

res=curl --request POST --header "PRIVATE-TOKEN: $GL_TOKEN" --url "https://gitlab.com/api/v4/projects/71852829/repository/tags?tag_name=bindings/go/${NEW_VERSION}&ref=${NEW_VERSION}"
if !res; then
    echo "❌ Error: failed to create bindings tag."
    exit 1
fi
