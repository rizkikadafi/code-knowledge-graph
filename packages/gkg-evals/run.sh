#!/bin/bash

#####
# This will be used as an entrypoint to trigger the dockerfile and run the evals against the multi-swe-bench repo
#####

# TODO:Clone the multi-swe-bench repo

# Build the dockerfile (with buildx support) - we might also be able to store it in a registry (and pull it from there)
docker buildx build --platform linux/amd64 -t gkg-evals . && docker run --rm gkg-evals

# Run the multi-swe-bench script against the dockerfile (might need help with gradle setup here)

# Emit the formatted results to a file (so it can be consumed by ci, etc)
