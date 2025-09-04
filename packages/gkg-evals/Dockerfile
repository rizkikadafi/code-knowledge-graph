FROM debian:bookworm-slim

WORKDIR /app

# System deps
RUN apt-get update && apt-get install -y curl git-all &&  curl https://mise.run | sh 
# RUN curl https://mise.run | sh && curl -LsSf https://astral.sh/uv/install.sh | sh
ENV PATH="/root/.local/bin:$PATH"

# Change shell to bash
SHELL ["/bin/bash", "-c"]

# Copy relevant files for installs
COPY ["mise.toml", "package.json", "/app/"]

# Config mise and mise environment
RUN mise trust && mise install && echo 'eval "$(mise activate bash)"' >> ~/.bashrc

# Configure opencode and downstream dependencies
RUN source ~/.bashrc && pnpm install

# Copy rest of files relevant to evals
COPY . .

# Install dependencies for the pipeline
RUN cd pipeline && source ~/.bashrc && uv sync && cd ..

# Execute the download pipeline as a layer
RUN source ~/.bashrc && PYTHONPATH=/app uv run --project pipeline python pipeline/src/download.py

# Execute the eval pipeline
CMD ["bash", "-c", "source ~/.bashrc && PYTHONPATH=/app uv run --project pipeline python pipeline/src/evals.py"]