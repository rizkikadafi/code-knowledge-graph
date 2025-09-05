FROM debian:bookworm-slim

WORKDIR /app

# System deps
RUN apt-get update && apt-get install -y curl git-all &&  curl https://mise.run | sh 
ENV PATH="/root/.local/bin:$PATH"

# Change shell to bash
SHELL ["/bin/bash", "-c"]

# Copy relevant files for installs
COPY ["mise.toml", "package.json", "/app/"]

# Config mise and mise environment
RUN mise trust && mise install && echo 'eval "$(mise activate bash)"' >> ~/.bashrc

# Configure opencode and downstream dependencies
RUN source ~/.bashrc && pnpm install

# Copy pipeline dependencies and download-related files
COPY pipeline/pyproject.toml pipeline/uv.lock pipeline/
COPY pipeline/src/constants.py pipeline/src/utils.py pipeline/src/download.py pipeline/src/
COPY fixtures/ fixtures/

# Install dependencies for the pipeline
RUN cd pipeline && source ~/.bashrc && uv sync && cd ..

# Execute the download pipeline as a layer
RUN source ~/.bashrc && PYTHONPATH=/app uv run --project pipeline python pipeline/src/download.py

# Copy the eval files (this layer will change more frequently)
COPY pipeline/src/evals.py pipeline/src/
COPY config/ config/

# Execute the eval pipeline
CMD ["bash", "-c", "source ~/.bashrc && PYTHONPATH=/app uv run --project pipeline python pipeline/src/evals.py"]