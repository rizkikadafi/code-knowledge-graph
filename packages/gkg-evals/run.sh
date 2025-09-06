#!/bin/bash

#####
# This will be used as an entrypoint to trigger the dockerfile and run the evals against the multi-swe-bench repo
#####

# TODO:Clone the multi-swe-bench repo

# Build the dockerfile (with buildx support) - we might also be able to store it in a registry (and pull it from there)
# Build from the knowledge-graph root directory with the Dockerfile in packages/gkg-evals/
cd ../../ && docker buildx build --platform linux/amd64 -f packages/gkg-evals/Dockerfile -t gkg-evals . && docker run --rm gkg-evals

# Run the multi-swe-bench script against the dockerfile (might need help with gradle setup here)

# Emit the formatted results to a file (so it can be consumed by ci, etc)
