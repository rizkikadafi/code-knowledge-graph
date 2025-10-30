# Nebula Graph Docker Compose Setup

This directory contains a docker-compose configuration for running Nebula Graph locally.

## Quick Start

```bash
# Start all services
docker-compose up -d

# Wait for services to initialize (about 10-20 seconds)
sleep 15

# Add storage host (required for first-time setup)
./add-storage-host.sh

# Check service status
docker-compose ps

# View logs
docker-compose logs -f nebula-graphd

# Stop all services
docker-compose down

# Stop and remove volumes (clears all data)
docker-compose down -v
```

## Services

- **nebula-metad**: Metadata service (port 9559)
- **nebula-graphd**: Graph query service (port 9669)
- **nebula-storaged**: Storage service (port 9779)
- **nebula-console**: Console tool for running queries
- **nebula-studio**: Web UI for visualizing and managing graphs (port 7001)

## Connecting to Nebula Graph

### Using Nebula Console (included container)

```bash
# Execute a command in the console container (authentication disabled)
docker exec -it gkg-nebula-console /usr/local/bin/nebula-console -addr nebula-graphd -port 9669 -u root -p ""

# Or with authentication enabled (default password: nebula)
docker exec -it gkg-nebula-console /usr/local/bin/nebula-console -addr nebula-graphd -port 9669 -u root -p nebula

# Or use docker-compose
docker-compose exec nebula-console /usr/local/bin/nebula-console -addr nebula-graphd -port 9669 -u root -p ""

# Run a single command
docker exec gkg-nebula-console /usr/local/bin/nebula-console -addr nebula-graphd -port 9669 -u root -p "" -e "SHOW HOSTS;"
```

### Using Nebula Studio (web UI)

Access Nebula Studio at `http://localhost:7001` after starting the services.

You can connect using:
- **Host**: `nebula-graphd` (or `localhost` if connecting from outside Docker network)
- **Port**: `9669`
- **Username**: `root`
- **Password**: `nebula` (if authentication is enabled) or leave empty (if authentication is disabled)

## Default Credentials

**Current Configuration (Authentication Disabled):**
- Authentication is currently **disabled** (`--enable_authorize=false`)
- You can connect with any username/password or leave credentials empty

**When Authentication is Enabled:**
- Username: `root`
- Password: `nebula`

To enable authentication, edit `nebula-graphd.conf` and set `--enable_authorize=true`, then restart the services.

## Configuration Files

- `nebula-metad.conf`: MetaD configuration
- `nebula-graphd.conf`: GraphD configuration  
- `nebula-storaged.conf`: StorageD configuration

## Ports

- MetaD: 9559 (external), 19559 (internal HTTP), 19560 (internal gRPC)
- GraphD: 9669 (external), 19669 (internal HTTP), 19670 (internal gRPC)
- StorageD: 9779 (external), 19779 (internal HTTP), 19780 (internal gRPC)
- Studio: 7001 (web UI)

## Data Persistence

Data is persisted in Docker volumes:
- `nebula-metad-data`: MetaD metadata
- `nebula-storaged-data`: StorageD data
- `nebula-*-logs`: Log files for each service

To start fresh, remove volumes:
```bash
docker-compose down -v
```

## Troubleshooting

### Connection Refused Error

If you get `connection refused` when connecting to `localhost:9669`:

1. **Ensure services are running**: `docker-compose ps`
2. **Add storage host** (required for first-time setup):
   ```bash
   ./add-storage-host.sh
   ```
3. **Wait for services to fully initialize**: GraphD needs StorageD to be registered before accepting client connections
4. **Check logs**:
   ```bash
   docker-compose logs nebula-graphd
   docker-compose logs nebula-storaged
   docker-compose logs nebula-metad
   ```

### Storage Host Not Registered

If StorageD logs show "Machine not existed", you need to add the storage host:
```bash
docker exec -it gkg-nebula-console /usr/local/bin/nebula-console -addr nebula-graphd -port 9669 -u root -p ""
```
Then run:
```sql
ADD HOSTS nebula-storaged:9779;
SHOW HOSTS;
```

### Connecting from Outside Docker Network

When connecting from outside the Docker network (e.g., from your host machine):
- Use `localhost` or `127.0.0.1` as the host
- Port `9669` should be accessible if Docker port mapping is correct
- Ensure GraphD is fully initialized (StorageD must be registered first)

