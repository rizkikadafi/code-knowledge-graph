#!/bin/bash
set -e

echo "🚀 Running semantic-release prepare script..."

# Get the new version from command line argument
NEW_VERSION="$1"

if [ -z "$NEW_VERSION" ]; then
    echo "❌ Error: NEW_VERSION is not provided as first argument. This script should be run by semantic-release."
    exit 1
fi

echo "📝 Updating version to: $NEW_VERSION"

# Update the VERSION file
echo "$NEW_VERSION" > VERSION
echo "✅ Updated VERSION file"

# Update root Cargo.toml workspace dependencies if they exist
if [ -f "Cargo.toml" ]; then
    if grep -q "cli.*version.*=" Cargo.toml; then
        sed -i.bak "s/cli.*version.*=.*/cli = { path = \"crates\/cli\", version = \"$NEW_VERSION\" }/" Cargo.toml
        echo "✅ Updated cli version reference in root Cargo.toml"
    fi
    if grep -q "indexer.*version.*=" Cargo.toml; then
        sed -i.bak "s/indexer.*version.*=.*/indexer = { path = \"crates\/indexer\", version = \"$NEW_VERSION\" }/" Cargo.toml
        echo "✅ Updated indexer version reference in root Cargo.toml"
    fi
fi

# Update all crate versions in the workspace
for crate_dir in crates/*/; do
    if [ -f "${crate_dir}Cargo.toml" ]; then
        crate_name=$(basename "$crate_dir")
        echo "📦 Updating $crate_name version..."
        
        # Update the version field in each Cargo.toml
        sed -i.bak "s/^version = \".*\"/version = \"$NEW_VERSION\"/" "${crate_dir}Cargo.toml"
        
        # Remove backup files
        rm -f "${crate_dir}Cargo.toml.bak"
        
        echo "✅ Updated $crate_name to version $NEW_VERSION"
    fi
done

# Update root package.json version
if [ -f "package.json" ]; then
    echo "📦 Updating root package.json version..."
    sed -i.bak "s/\"version\": \".*\"/\"version\": \"$NEW_VERSION\"/" package.json
    rm -f package.json.bak
    echo "✅ Updated root package.json to version $NEW_VERSION"
fi

# Update all nested package.json files in packages directory
for package_dir in packages/*/; do
    if [ -f "${package_dir}package.json" ]; then
        package_name=$(basename "$package_dir")
        echo "📦 Updating $package_name package.json version..."
        
        # Update the version field in each package.json
        sed -i.bak "s/\"version\": \".*\"/\"version\": \"$NEW_VERSION\"/" "${package_dir}package.json"
        
        # Remove backup files
        rm -f "${package_dir}package.json.bak"
        
        echo "✅ Updated $package_name package.json to version $NEW_VERSION"
    fi
done

# Update package-lock.json to reflect new versions
if [ -f "package-lock.json" ]; then
    echo "🔄 Updating package-lock.json..."
    npm install --package-lock-only
    echo "✅ Updated package-lock.json"
fi

# Update Cargo.lock to reflect new versions
echo "🔄 Updating Cargo.lock..."
cargo update --workspace
echo "✅ Updated Cargo.lock"

echo "🎉 All Cargo and package.json versions updated to $NEW_VERSION!" 
