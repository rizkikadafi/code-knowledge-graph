---
title: Installation
description: Install GitLab Knowledge Graph on Linux, macOS, or Windows
---

# Installation

GitLab Knowledge Graph (`gkg`) can be installed on Linux, macOS, and Windows using our automated installation scripts.

## System Requirements

- **Operating System**: Linux (x86_64, aarch64), macOS (Intel, Apple Silicon), or Windows (x86_64)
- **Git LFS**: Required for downloading pre-compiled binaries
- **Internet Connection**: For downloading the latest release

## Quick Install

### Linux and macOS

**One-line installation (latest version):**
```bash
curl -fsSL https://gitlab.com/gitlab-org/rust/knowledge-graph/-/raw/main/install.sh | bash
```

**Install specific version:**
```bash
curl -fsSL https://gitlab.com/gitlab-org/rust/knowledge-graph/-/raw/main/install.sh | bash -s -- --version v0.6.0
```

**Force reinstall:**
```bash
curl -fsSL https://gitlab.com/gitlab-org/rust/knowledge-graph/-/raw/main/install.sh | bash -s -- --force
```

### Windows

> **Note**: The following commands should be executed in Windows PowerShell.

**One-line installation (latest version):**
```powershell
irm https://gitlab.com/gitlab-org/rust/knowledge-graph/-/raw/main/install.ps1 | iex
```

**Install specific version:**
```powershell
irm https://gitlab.com/gitlab-org/rust/knowledge-graph/-/raw/main/install.ps1 -OutFile install.ps1; .\install.ps1 -Version v0.6.0
```

**Force reinstall:**
```powershell
irm https://gitlab.com/gitlab-org/rust/knowledge-graph/-/raw/main/install.ps1 -OutFile install.ps1; .\install.ps1 -Force
```

## Authentication

If you're installing from a private GitLab instance or need authentication:

### Linux/macOS
```bash
GITLAB_TOKEN="your-token" curl -fsSL https://gitlab.com/gitlab-org/rust/knowledge-graph/-/raw/main/install.sh | bash
```

### Windows
```powershell
$env:GITLAB_TOKEN="your-token"; irm https://gitlab.com/gitlab-org/rust/knowledge-graph/-/raw/main/install.ps1 | iex
```

## Installation Locations

The `gkg` binary is installed to:

- **Linux/macOS**: `~/.local/bin/gkg`
- **Windows**: `%LOCALAPPDATA%\Programs\gkg\gkg.exe`

The installer automatically adds the binary location to your PATH. You may need to restart your terminal or source your shell configuration file.

## Git LFS Setup

GitLab Knowledge Graph requires Git LFS for downloading pre-compiled binaries. If you don't have Git LFS installed:

### Linux (Ubuntu/Debian)
```bash
sudo apt install git-lfs
git lfs install
```

### Linux (CentOS/RHEL/Fedora)
```bash
sudo yum install git-lfs  # CentOS/RHEL
sudo dnf install git-lfs  # Fedora
git lfs install
```

### macOS
```bash
brew install git-lfs
git lfs install
```

### Windows
Download and install from [Git LFS releases](https://github.com/git-lfs/git-lfs/releases), then:
```cmd
git lfs install
```

## Verify Installation

After installation, verify that `gkg` is working correctly:

```bash
gkg --version
```

You should see output similar to:
```
gkg 0.6.0
```

## Troubleshooting

### Permission Denied
If you get permission errors, make sure the binary is executable:
```bash
chmod +x ~/.local/bin/gkg  # Linux/macOS
```

### Command Not Found
If `gkg` is not found after installation:

1. **Restart your terminal** or open a new one
2. **Source your shell configuration**:
   ```bash
   source ~/.bashrc  # or ~/.zshrc, ~/.profile
   ```
3. **Check PATH**: Ensure `~/.local/bin` is in your PATH
4. **Manual PATH update** (if needed):
   ```bash
   echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.bashrc
   source ~/.bashrc
   ```

### Download Failures
If installation fails to download:

1. **Check internet connection**
2. **Verify Git LFS is installed**: `git lfs version`
3. **Check GitLab access**: Ensure you can access the repository
4. **Use authentication**: Set `GITLAB_TOKEN` if needed

### Windows-Specific Issues
- **PowerShell Execution Policy**: You may need to temporarily allow script execution:
  ```powershell
  Set-ExecutionPolicy -ExecutionPolicy RemoteSigned -Scope CurrentUser
  ```
- **Antivirus Software**: Some antivirus programs may block the download or execution

## Manual Installation

If the automated installers don't work, you can manually download and install:

1. Go to the [releases page](https://gitlab.com/gitlab-org/rust/knowledge-graph/-/releases)
2. Download the appropriate archive for your platform
3. Extract the `gkg` binary
4. Move it to a directory in your PATH
5. Make it executable (Linux/macOS): `chmod +x gkg`

## Building from Source

For development or if pre-built binaries aren't available for your platform:

1. Install [Rust](https://rustup.rs/)
2. Clone the repository:
   ```bash
   git clone https://gitlab.com/gitlab-org/rust/knowledge-graph.git
   cd knowledge-graph
   ```
3. Build and install:
   ```bash
   cargo build --release --bin gkg
   # Binary will be at target/release/gkg
   ```

## Next Steps

Once installed, continue to the [Quick Start](/getting-started/quick-start) guide to learn how to use GitLab Knowledge Graph. 