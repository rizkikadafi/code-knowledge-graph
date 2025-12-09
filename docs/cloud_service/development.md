# Cloud Service Development Environment

This guide describes how to set up a local Kubernetes stack with Siphon, NATS, and the Knowledg Graph services for development.

## Prerequisites

- [Colima](https://github.com/abiosoft/colima) or another Kubernetes runtime
- [GDK](https://gitlab.com/gitlab-org/gitlab-development-kit) with PostgreSQL
- [mise](https://mise.jdx.dev) for tool management

## Setup

### 1. Start Kubernetes Runtime

The fastest way is to use Colima with Kubernetes enabled:

```bash
colima start --kubernetes --vm-type=vz --vz-rosetta
```

The `--vz-rosetta` flag enables Rosetta emulation to ensure correct behavior for x64 images on Apple Silicon.

### 2. Configure GDK PostgreSQL

Set WAL mode to `logical`:

1. Open `/path/to/gdk/postgresql/data/postgresql.conf`
2. Edit and uncomment the setting: `wal_level = logical`

Configure PostgreSQL to listen on TCP:

```bash
gdk config set postgresql.host localhost
gdk reconfigure
```

### 3. Grant Database Permissions

Connect to PostgreSQL and create the container user:

```bash
gdk psql
```

```sql
CREATE ROLE nonroot WITH LOGIN PASSWORD '';
ALTER ROLE nonroot WITH SUPERUSER;
```

### 4. Install Development Tools

```bash
mise install
```

This installs Tilt, Helm, and other required tools.

### 5. Run the Stack

```bash
tilt up
```

This starts the full local Kubernetes stack with all required services.
