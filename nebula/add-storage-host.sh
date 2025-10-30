#!/bin/bash
# Script to add storage host to Nebula Graph MetaD
# This needs to be run after services start

echo "Waiting for GraphD to be ready..."
sleep 10

echo "Checking if storage host is already registered..."
RESULT=$(docker exec gkg-nebula-console /usr/local/bin/nebula-console -addr nebula-graphd -port 9669 -u root -p "" -e "SHOW HOSTS;" 2>&1 | grep -i "nebula-storaged" || echo "NOT_FOUND")

if echo "$RESULT" | grep -q "ONLINE"; then
    echo "Storage host is already registered!"
    exit 0
fi

echo "Storage host not found. Attempting to add..."
echo "Note: You may need to manually add the storage host using:"
echo "  docker exec -it gkg-nebula-console /usr/local/bin/nebula-console -addr nebula-graphd -port 9669 -u root -p \"\""
echo "Then run: ADD HOSTS nebula-storaged:9779;"
echo ""
echo "Alternatively, wait a bit longer - StorageD may auto-register."

