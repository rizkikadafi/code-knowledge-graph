#!/bin/bash
set -e

if command -v gitlab-xtasks > /dev/null 2>&1; then
    if [ "$1" = "--auto-fix" ]; then
        echo "Fixing file newlines..."
        gitlab-xtasks lint verify-newlines --file-extensions rs,md,yml,yaml,toml,astro,js,ts,json,mdx,vue,rb,css,mjs --directory . --fix
    else
        echo "Verifying file newlines..."
        gitlab-xtasks lint verify-newlines --file-extensions rs,md,yml,yaml,toml,astro,js,ts,json,mdx,vue,rb,css,mjs --directory .
    fi
else
    echo "gitlab-xtasks not found. Install with: cargo install --git https://gitlab.com/gitlab-org/rust/gitlab-xtasks"
    exit 1
fi