#!/bin/bash
set -e

echo "Verifying file newlines..."

if command -v gitlab-xtasks > /dev/null 2>&1; then
    gitlab-xtasks lint verify-newlines --file-extensions rs,md,yml,yaml,toml,astro,js,ts,json,mdx,vue,rb,css,mjs --directory .
else
    echo "gitlab-xtasks not found. Install with: cargo install --git https://gitlab.com/gitlab-org/rust/gitlab-xtasks"
    exit 1
fi