from dataclasses import dataclass, field
import json
import subprocess
from typing import Optional
from pipeline.src.utils import FixtureMetadata
from dotenv import load_dotenv
import os
from pipeline.src.utils import MultiSweBenchPatch
from pipeline.src.constants import OPENCODE_AUTH_PATH, OPENCODE_CONFIG_PATH

load_dotenv()
LOCAL = os.getenv("LOCAL") == "1"

OPENCODE_DEFAULT_MODEL = "anthropic/claude-sonnet-4-20250514"
OPENCODE_DEFAULT_PROMPT = "You are a helpful assistant."
OPENCODE_DEFAULT_BUILD_AGENT_DESCRIPTION = "Builds the code"

OPENCODE_MUTATING_TOOLS = {"write", "edit", "patch", "todowrite"}

OPENCODE_DEFAULT_LSP_SETTINGS = {
    "typescript": {"disabled": True},
    "eslint": {"disabled": True},
    "gopls": {"disabled": True},
    "ruby-lsp": {"disabled": True},
    "pyright": {"disabled": True},
    "elixir-ls": {"disabled": True},
    "zls": {"disabled": True},
    "csharp": {"disabled": True},
    "vue": {"disabled": True},
    "rust": {"disabled": True},
    "clangd": {"disabled": True},
}

# https://opencode.ai/docs/agents/#available-tools
OPENCODE_DEFAULT_TOOLS = ["write", "edit", "read", "grep", "glob", "list", "patch", "todowrite", "todoread"]

OPENCODE_DEFAULT_MCP = {
    "knowledge-graph": {
        "type": "remote",
        "url": "http://localhost:27495/mcp",
        "enabled": True
    }
}

def test_opencode():
    if LOCAL:
        opencode_output = subprocess.run(["opencode", "--help"], capture_output=True)
    else:
        opencode_output = subprocess.run(
            ["npx", "opencode-ai", "--help"], capture_output=True
        )
    print(opencode_output.stderr.decode("utf-8"))
    print(opencode_output.stdout.decode("utf-8"))

@dataclass
class OpenCodeConfig:
    model: str = OPENCODE_DEFAULT_MODEL
    description: str = OPENCODE_DEFAULT_BUILD_AGENT_DESCRIPTION
    prompt: str = OPENCODE_DEFAULT_PROMPT
    tools: list[str] = field(default_factory=lambda: OPENCODE_DEFAULT_TOOLS.copy())
    mcp: Optional[dict] = field(default_factory=lambda: OPENCODE_DEFAULT_MCP.copy())

    def to_json(self, use_gkg: bool = False):
        mcp_tools = {"knowledge-graph*": True} if use_gkg else {}
        return json.dumps(
            {
                "$schema": "https://opencode.ai/config.json",
                "agent": {
                    "build": {
                        # "description": self.description,
                        "mode": "primary",
                        "model": self.model,
                        # "prompt": self.prompt,
                        "tools": {tool: True for tool in set(self.tools)} | mcp_tools,
                    }
                },
                "permission": {
                    tool: "allow"
                    for tool in set(self.tools)
                    if tool in OPENCODE_MUTATING_TOOLS
                },
                "mcp": self.mcp,
                "lsp": OPENCODE_DEFAULT_LSP_SETTINGS,
            },
            indent=4,
        )

class Opencode:
    def __init__(self):
        self.setup_config()
        self.setup_auth()

    def setup_config(self):
        config = OpenCodeConfig()
        with open(OPENCODE_CONFIG_PATH, "w") as f:
            f.write(config.to_json())

    def setup_auth(self):
        anthropic_api_key = os.getenv("ANTHROPIC_API_KEY")
        if anthropic_api_key is None:
            raise ValueError("anthropic_api_key is not set")

        with open(OPENCODE_AUTH_PATH, "w") as f:
            auth_data = {
                "anthropic" : {
                    "type": "api",
                    "key": anthropic_api_key
                }
            }
            json.dump(auth_data, f)

    def run(self, fixture: FixtureMetadata) -> MultiSweBenchPatch:
        if len(fixture.resolved_issues) == 0:
            raise ValueError("No issues to fix")
        issue = fixture.resolved_issues[0]

        user_prompt = """
        Fix the following Github issue for the codebase:
        <issue>
        <title>
        {issue.title}
        </title>
        <description>
        {issue.body}
        </issue>
        """.format(issue=issue)

        print(f"Running opencode for {fixture.org}/{fixture.repo}#{fixture.number}")
        print(f"Working directory: {fixture.worktree_path}")
        print(f"Command: opencode run '{user_prompt[:100]}...'")
        
        # Run opencode and capture output to see what's happening
        result = subprocess.run(
            ["opencode", "run", user_prompt], 
            cwd=fixture.worktree_path,
            capture_output=True,
            text=True
        )
        
        print(f"OpenCode exit code: {result.returncode}")
        
        if result.returncode != 0:
            print(f"WARNING: OpenCode failed with exit code {result.returncode}")

        # get git diff from the worktree directory
        git_diff = subprocess.run(["git", "diff", "HEAD"], cwd=fixture.worktree_path, capture_output=True)

        if git_diff.returncode != 0:
            raise ValueError("Failed to get git diff")

        # Then rollback the changes (both modified and new files)
        subprocess.run(["git", "restore", "."], cwd=fixture.worktree_path)
        subprocess.run(["git", "clean", "-fd"], cwd=fixture.worktree_path)

        return MultiSweBenchPatch(
            org=fixture.org,
            repo=fixture.repo,
            number=fixture.number,
            patch=git_diff.stdout.decode("utf-8")
        )

    def metrics(self):
        pass