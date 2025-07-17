#!/bin/bash
set -euo pipefail

# Script to sign and notarize macOS binaries
# Usage: ./scripts/macos-sign-notarize.sh <path-to-binary>

# Check if binary path is provided
if [ $# -eq 0 ]; then
    echo "Error: No binary path provided"
    echo "Usage: $0 <path-to-binary>"
    exit 1
fi

BINARY_PATH="$1"
BINARY_NAME=$(basename "$BINARY_PATH")

# Initialize variables for cleanup
KEYCHAIN_NAME="build.keychain"
P12_FILE=""
API_KEY_PATH=""
ZIP_FILE=""

# Cleanup function
cleanup() {
    local exit_code=$?
    echo "Performing cleanup..."
    
    # Delete temporary keychain if it exists
    if security list-keychains | grep -q "$KEYCHAIN_NAME"; then
        echo "Deleting temporary keychain..."
        security delete-keychain "$KEYCHAIN_NAME" 2>/dev/null || true
    fi
    
    # Remove temporary files
    [ -n "$P12_FILE" ] && [ -f "$P12_FILE" ] && rm -f "$P12_FILE"
    [ -n "$API_KEY_PATH" ] && [ -f "$API_KEY_PATH" ] && rm -f "$API_KEY_PATH"
    [ -n "$ZIP_FILE" ] && [ -f "$ZIP_FILE" ] && rm -f "$ZIP_FILE"
    
    echo "Cleanup completed"
    exit $exit_code
}

# Set up cleanup trap
trap cleanup EXIT INT TERM

# Validate required environment variables and files
if [ -z "${APPLE_DEVELOPER_ID_CERTIFICATE_PASSWORD:-}" ]; then
    echo "Error: APPLE_DEVELOPER_ID_CERTIFICATE_PASSWORD environment variable is not set"
    exit 1
fi

if [ ! -f "${APPLE_DEVELOPER_ID_CERTIFICATE_PEM:-}" ]; then
    echo "Error: APPLE_DEVELOPER_ID_CERTIFICATE_PEM file not found at: ${APPLE_DEVELOPER_ID_CERTIFICATE_PEM:-}"
    exit 1
fi

if [ ! -f "${APPSTORE_CONNECT_API_KEY_FILE:-}" ]; then
    echo "Error: APPSTORE_CONNECT_API_KEY_FILE file not found at: ${APPSTORE_CONNECT_API_KEY_FILE:-}"
    exit 1
fi

if [ ! -f "$BINARY_PATH" ]; then
    echo "Error: Binary not found at: $BINARY_PATH"
    exit 1
fi

echo "Starting code signing and notarization process for: $BINARY_NAME"

# Import certificate to keychain
echo "Importing certificate to keychain..."
KEYCHAIN_PASSWORD=$(openssl rand -base64 32)

# Create temporary keychain
security create-keychain -p "$KEYCHAIN_PASSWORD" "$KEYCHAIN_NAME"
security set-keychain-settings -lut 21600 "$KEYCHAIN_NAME"
security unlock-keychain -p "$KEYCHAIN_PASSWORD" "$KEYCHAIN_NAME"

# Convert PEM to P12 format
P12_FILE="$(mktemp).p12"
P12_PASSWORD=$(openssl rand -base64 32)
openssl pkcs12 -export \
    -in "$APPLE_DEVELOPER_ID_CERTIFICATE_PEM" \
    -out "$P12_FILE" \
    -passin "pass:$APPLE_DEVELOPER_ID_CERTIFICATE_PASSWORD" \
    -passout "pass:$P12_PASSWORD" \
    -legacy

# Import certificate
security import "$P12_FILE" -k "$KEYCHAIN_NAME" -P "$P12_PASSWORD" -T /usr/bin/codesign -T /usr/bin/security
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$KEYCHAIN_PASSWORD" "$KEYCHAIN_NAME"

# Add keychain to search list
security list-keychains -d user -s "$KEYCHAIN_NAME" $(security list-keychains -d user | sed 's/\"//g')

# Get developer ID from certificate
echo "Available identities:"
security find-identity -v -p codesigning "$KEYCHAIN_NAME"

echo "Reading Developer ID from keychain..."
DEVELOPER_ID=$(security find-identity -v -p codesigning "$KEYCHAIN_NAME" | grep "Developer ID Application" | head -1 | awk -F'"' '{print $2}')

if [ -z "$DEVELOPER_ID" ]; then
    echo "Error: Could not find Developer ID Application certificate"
    exit 1
fi
# Sign the binary
echo "Signing binary..."
codesign --force --timestamp --options runtime --sign "$DEVELOPER_ID" "$BINARY_PATH"

# Verify signature
echo "Verifying signature..."
codesign --verify --deep --strict --verbose=2 "$BINARY_PATH"

# Create ZIP for notarization
echo "Creating ZIP for notarization..."
ZIP_FILE="${BINARY_NAME}.zip"
ditto -c -k --keepParent "$BINARY_PATH" "$ZIP_FILE"

# Parse App Store Connect API key
API_KEY_ID=$(jq -r '.key_id' "$APPSTORE_CONNECT_API_KEY_FILE")
API_ISSUER_ID=$(jq -r '.issuer_id' "$APPSTORE_CONNECT_API_KEY_FILE")
API_KEY=$(jq -r '.private_key' "$APPSTORE_CONNECT_API_KEY_FILE")

# Create temporary API key file
API_KEY_PATH="$(mktemp)"
echo "$API_KEY" > "$API_KEY_PATH"

# Submit for notarization
echo "Submitting for notarization..."
NOTARIZATION_OUTPUT=$(xcrun notarytool submit "$ZIP_FILE" \
    --key-id "$API_KEY_ID" \
    --issuer "$API_ISSUER_ID" \
    --key "$API_KEY_PATH" \
    --wait 2>&1)
NOTARIZATION_EXIT=$?
echo "$NOTARIZATION_OUTPUT"

# Extract submission ID for potential logging
SUBMISSION_ID=$(echo "$NOTARIZATION_OUTPUT" | grep -oP 'id: \K[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}' | head -1)

if [ $NOTARIZATION_EXIT -ne 0 ]; then
    echo "Error: Notarization failed"
    if [ -n "$SUBMISSION_ID" ]; then
        echo "Fetching notarization log..."
        xcrun notarytool log "$SUBMISSION_ID" \
            --key-id "$API_KEY_ID" \
            --issuer "$API_ISSUER_ID" \
            --key "$API_KEY_PATH"
    else
        echo "Could not extract submission ID for logging"
    fi
    exit 1
fi

echo "Notarization successful!"

# Staple the notarization ticket to the binary
echo "Stapling notarization ticket..."
xcrun stapler staple "$BINARY_PATH"

# Verify stapling
echo "Verifying stapled ticket..."
xcrun stapler validate "$BINARY_PATH"

echo "Code signing and notarization completed successfully!"
