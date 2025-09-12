FROM debian:bookworm-slim

WORKDIR /app

# System deps
RUN apt-get update && apt-get install -y curl git-all build-essential cmake libclang-dev &&  curl https://mise.run | sh 
ENV PATH="/root/.local/bin:$PATH"

# Change shell to bash
SHELL ["/bin/bash", "-c"]

# Copy relevant files for installs
COPY ["packages/gkg-evals/mise.toml", "packages/gkg-evals/package.json", "/app/"]

# Config mise and mise environment
RUN mise trust && mise install && echo 'eval "$(mise activate bash)"' >> ~/.bashrc

# Configure opencode and downstream dependencies
RUN source ~/.bashrc && pnpm install

# Copy pipeline dependencies and download-related files
COPY packages/gkg-evals/pipeline/pyproject.toml packages/gkg-evals/pipeline/uv.lock pipeline/
COPY packages/gkg-evals/pipeline/src/constants.py packages/gkg-evals/pipeline/src/utils.py packages/gkg-evals/pipeline/src/download.py pipeline/src/
COPY packages/gkg-evals/fixtures/ fixtures/

# Install dependencies for the pipeline
RUN cd pipeline && source ~/.bashrc && uv sync && cd ..

# Execute the download pipeline as a layer
RUN source ~/.bashrc && PYTHONPATH=/app uv run --project pipeline python pipeline/src/download.py

# Do ls and see what we have
CMD ["ls", "-la"]

# # Copy the knowledge-graph repo (so we can run the mcp server) - fixed paths  
# COPY crates /app/knowledge-graph/crates/
# COPY ["mise.toml", "Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "/app/knowledge-graph/"]

# # Build the knowledge-graph repo
# RUN cd knowledge-graph && mise trust && mise install && source ~/.bashrc && cargo build --release -p gkg --features http-server/no-frontend && cargo install --path crates/gkg --features http-server/no-frontend && cd ..

# # Copy the eval files (this layer will change more frequently)
# COPY packages/gkg-evals/pipeline/src/evals.py packages/gkg-evals/pipeline/src/opencode.py pipeline/src/

# # Execute the eval pipeline
# CMD ["bash", "-c", "source ~/.bashrc && PYTHONPATH=/app uv run --project pipeline python pipeline/src/evals.py"]