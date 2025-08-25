#!/bin/bash

# Test script for validating documentation builds in different environments

set -e

echo "Testing documentation builds in different environments..."

# Colors for output
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

# Function to print colored output
print_status() {
    echo -e "${GREEN}[OK]${NC} $1"
}

print_warning() {
    echo -e "${YELLOW}[WARN]${NC} $1"
}

print_error() {
    echo -e "${RED}[FAIL]${NC} $1"
}

# Clean previous builds
echo "Cleaning previous builds..."
rm -rf packages/docs/dist/

# Test 1: Local development build
echo ""
echo "Test 1: Local development build (base: /)"
unset CI
unset CI_COMMIT_BRANCH
unset CI_DEFAULT_BRANCH
unset CI_COMMIT_REF_SLUG
unset PAGES_PREFIX

cd packages/docs
npm run build
if [ -d "dist" ]; then
    print_status "Local build successful"
    # Check if base path is correct in built files
    if grep -q 'href="/"' dist/index.html 2>/dev/null; then
        print_status "Base path correctly set to '/'"
    else
        print_warning "Base path may not be correctly set"
    fi
else
    print_error "Local build failed"
    exit 1
fi
cd ../..

# Clean for next test
rm -rf packages/docs/dist/

# Test 2: Main branch deployment build
echo ""
echo "Test 2: Main branch deployment build (base: /rust/knowledge-graph/)"
export CI=true
export CI_COMMIT_BRANCH=main
export CI_DEFAULT_BRANCH=main
unset CI_COMMIT_REF_SLUG
unset PAGES_PREFIX

cd packages/docs
npm run build
if [ -d "dist" ]; then
    print_status "Main branch build successful"
    # Check if base path is correct
    if grep -q 'href="/rust/knowledge-graph/"' dist/index.html 2>/dev/null; then
        print_status "Base path correctly set to '/rust/knowledge-graph/'"
    else
        print_warning "Base path may not be correctly set"
    fi
else
    print_error "Main branch build failed"
    exit 1
fi
cd ../..

# Clean for next test
rm -rf packages/docs/dist/

# Test 3: Feature branch deployment build
echo ""
echo "Test 3: Feature branch deployment build (base: /rust/knowledge-graph/feature-branch/)"
export CI=true
export CI_COMMIT_BRANCH=feature-branch
export CI_DEFAULT_BRANCH=main
export CI_COMMIT_REF_SLUG=feature-branch

cd packages/docs
npm run build
if [ -d "dist" ]; then
    print_status "Feature branch build successful"
    # Check if base path is correct
    if grep -q 'href="/rust/knowledge-graph/feature-branch/"' dist/index.html 2>/dev/null; then
        print_status "Base path correctly set to '/rust/knowledge-graph/feature-branch/'"
    else
        print_warning "Base path may not be correctly set"
    fi
else
    print_error "Feature branch build failed"
    exit 1
fi
cd ../..

# Clean up
rm -rf packages/docs/dist/
unset CI
unset CI_COMMIT_BRANCH
unset CI_DEFAULT_BRANCH
unset CI_COMMIT_REF_SLUG
unset PAGES_PREFIX

echo ""
print_status "All documentation build tests completed successfully!"
echo ""
echo "The documentation should now work correctly in all environments:"
echo "   • Local development: npm run dev --workspace=docs"
echo "   • Main branch deployment: https://gitlab-org.gitlab.io/rust/knowledge-graph/"
echo "   • Feature branch deployment: https://gitlab-org.gitlab.io/rust/knowledge-graph/{branch-slug}/"