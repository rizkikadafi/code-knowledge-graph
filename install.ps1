# GitLab Knowledge Graph (gkg) Installation Script for Windows
# Usage: irm https://example.com/install.ps1 | iex
#    or: irm https://example.com/install.ps1 -OutFile install.ps1; .\install.ps1 -Version v1.2.3
#    or: $env:GITLAB_TOKEN="your-token"; irm https://example.com/install.ps1 | iex

param(
    [string]$Version = "",
    [switch]$Force,
    [switch]$Help
)

$ErrorActionPreference = "Stop"

# Configuration
$GkgName = "GitLab Knowledge Graph (gkg)"
$BinaryName = "gkg"
$InstallDir = "$env:LOCALAPPDATA\Programs\gkg"
$Platform = "windows"
$Arch = "x86_64"
$ProjectPath = "gitlab-org%2Frust%2Fknowledge-graph"

# Colors for output
function Write-Success { Write-Host $args -ForegroundColor Green }
function Write-Error { Write-Host $args -ForegroundColor Red }
function Write-Warning { Write-Host $args -ForegroundColor Yellow }

# Show usage
if ($Help) {
    @"
Usage: .\install.ps1 [OPTIONS]

OPTIONS:
    -Version VERSION    Install specific version (e.g., v1.2.3)
    -Force             Force installation even if gkg already exists
    -Help              Show this help message

ENVIRONMENT VARIABLES:
    GITLAB_TOKEN       GitLab personal access token for authentication

EXAMPLES:
    # Install latest version
    irm https://example.com/install.ps1 | iex

    # Install specific version
    irm https://example.com/install.ps1 -OutFile install.ps1; .\install.ps1 -Version v1.2.3

    # Install with GitLab authentication
    `$env:GITLAB_TOKEN="your-token"; irm https://example.com/install.ps1 | iex

    # Force reinstall
    irm https://example.com/install.ps1 -OutFile install.ps1; .\install.ps1 -Force
"@
    exit 0
}

Write-Host "=== $GkgName Installation Script ===" -ForegroundColor Cyan
Write-Host ""

# Check if gkg already exists
$gkgPath = Join-Path $InstallDir "$BinaryName.exe"
if ((Test-Path $gkgPath) -and -not $Force) {
    Write-Warning "$GkgName is already installed at $gkgPath"
    Write-Host "Use -Force to reinstall."
    exit 0
}

# Create install directory
if (!(Test-Path $InstallDir)) {
    New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
}

# Construct download URLs using GitLab API v4
$artifactName = "$BinaryName-$Platform-$Arch.tar.gz"
if ($Version) {
    Write-Host "Installing $GkgName version $Version..."
    $downloadUrl = "https://gitlab.com/api/v4/projects/$ProjectPath/releases/$Version/downloads/$artifactName"
    $checksumUrl = "https://gitlab.com/api/v4/projects/$ProjectPath/releases/$Version/downloads/$artifactName.sha256"
} else {
    Write-Host "Installing latest version of $GkgName..."
    $downloadUrl = "https://gitlab.com/api/v4/projects/$ProjectPath/releases/permalink/latest/downloads/$artifactName"
    $checksumUrl = "https://gitlab.com/api/v4/projects/$ProjectPath/releases/permalink/latest/downloads/$artifactName.sha256"
}

# Prepare headers for authentication
$headers = @{}
if ($env:GITLAB_TOKEN) {
    Write-Host "Using GitLab authentication token..."
    $headers["Authorization"] = "Bearer $env:GITLAB_TOKEN"
}

# Download the tarball
$tempDir = New-TemporaryFile | ForEach-Object { Remove-Item $_; New-Item -ItemType Directory -Path $_ }
$tarballPath = Join-Path $tempDir $artifactName

try {
    Write-Host "Downloading $GkgName for $Platform-$Arch..."
    $webRequestParams = @{
        Uri = $downloadUrl
        OutFile = $tarballPath
        Headers = $headers
        UseBasicParsing = $true
    }
    Invoke-WebRequest @webRequestParams
} catch {
    if (-not $env:GITLAB_TOKEN) {
        Write-Error "Failed to download $GkgName. If the repository requires authentication, please set GITLAB_TOKEN environment variable."
    } else {
        Write-Error "Failed to download $GkgName. Please check your internet connection, GitLab token permissions, and the version number."
    }
    Remove-Item -Recurse -Force $tempDir
    exit 1
}

# Download and verify checksum
Write-Host "Downloading checksum..."
$checksumPath = Join-Path $tempDir "$artifactName.sha256"
try {
    $webRequestParams = @{
        Uri = $checksumUrl
        OutFile = $checksumPath
        Headers = $headers
        UseBasicParsing = $true
    }
    Invoke-WebRequest @webRequestParams
} catch {
    Write-Error "Failed to download checksum file. Cannot verify download integrity."
    Remove-Item -Recurse -Force $tempDir
    exit 1
}

Write-Host "Verifying checksum..."
try {
    $expectedChecksum = (Get-Content $checksumPath -Raw).Trim().Split()[0]
    $actualChecksum = (Get-FileHash $tarballPath -Algorithm SHA256).Hash.ToLower()
    
    if ($expectedChecksum -ne $actualChecksum) {
        throw "Checksum verification failed!`nExpected: $expectedChecksum`nActual: $actualChecksum"
    }
    Write-Success "Checksum verified successfully."
} catch {
    Write-Error $_
    Remove-Item -Recurse -Force $tempDir
    exit 1
}

# Extract the tarball (requires tar in Windows 10+)
Write-Host "Extracting $BinaryName..."
try {
    tar -xzf $tarballPath -C $tempDir
} catch {
    Write-Error "Failed to extract the tarball. Make sure 'tar' is available (Windows 10+ required)."
    Remove-Item -Recurse -Force $tempDir
    exit 1
}

# Find and move the gkg binary
$extractedBinary = Get-ChildItem -Path $tempDir -Filter "$BinaryName.exe" -Recurse | Select-Object -First 1
if (-not $extractedBinary) {
    # Try without .exe extension
    $extractedBinary = Get-ChildItem -Path $tempDir -Filter $BinaryName -Recurse | Select-Object -First 1
}

if (-not $extractedBinary) {
    Write-Error "$BinaryName binary not found in the extracted files."
    Remove-Item -Recurse -Force $tempDir
    exit 1
}

# Move to install directory
Write-Host "Installing $BinaryName to $InstallDir..."
$finalPath = Join-Path $InstallDir "$BinaryName.exe"
Move-Item -Path $extractedBinary.FullName -Destination $finalPath -Force

# Clean up temp directory
Remove-Item -Recurse -Force $tempDir

# Update PATH
$userPath = [Environment]::GetEnvironmentVariable("PATH", "User")
if ($userPath -notlike "*$InstallDir*") {
    Write-Host "Updating PATH..."
    $newPath = "$InstallDir;$userPath"
    [Environment]::SetEnvironmentVariable("PATH", $newPath, "User")
    
    # Update current session
    $env:PATH = "$InstallDir;$env:PATH"
    
    Write-Warning "PATH has been updated. You may need to restart your terminal for changes to take effect."
} else {
    Write-Host "PATH already contains $InstallDir"
}

Write-Success "$GkgName has been successfully installed to $finalPath"
Write-Host ""
Write-Success "Installation complete!"
Write-Host ""
Write-Host "To verify the installation, run: gkg --version"
Write-Host ""
Write-Host "If the command is not found, please restart your terminal or run:"
Write-Host "  `$env:PATH = `"$InstallDir;`$env:PATH`""
