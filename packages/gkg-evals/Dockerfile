FROM debian:bookworm-slim

WORKDIR /app

# System deps
RUN apt-get update && apt-get install -y curl
RUN curl https://mise.run | sh && curl -LsSf https://astral.sh/uv/install.sh | sh
ENV PATH="/root/.local/bin:$PATH"

# Config mise
COPY mise.toml .
RUN mise trust && mise install

# Set up mise environment
RUN echo 'eval "$(mise activate bash)"' >> ~/.bashrc
SHELL ["/bin/bash", "-c"]

# Configure opencode (run with mise environment)
COPY package.json .
RUN source ~/.bashrc && pnpm install

# Copy rest of files relevant to evals
COPY . .

# Test opencode
# CMD ["bash", "-c", "source ~/.bashrc && npx opencode-ai --help"]

CMD ["bash", "-c", "source ~/.bashrc && ./eval.sh"]