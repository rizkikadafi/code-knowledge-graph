from dataclasses import dataclass, field
import json
from typing import Optional

OPENCODE_DEFAULT_MODEL = "anthropic/claude-sonnet-4-20250514"
OPENCODE_DEFAULT_PROMPT = "You are a helpful assistant."
OPENCODE_DEFAULT_BUILD_AGENT_DESCRIPTION = "Builds the code"

OPENCODE_MUTATING_TOOLS = {
    "write",
    "edit"
}

OPENCODE_DEFAULT_LSP_SETTINGS = {
    "typescript": {
        "disabled": True
    },
    "eslint": {
        "disabled": True
    },
    "gopls": {
        "disabled": True
    },
    "ruby-lsp": {
        "disabled": True
    },
    "pyright": {
        "disabled": True
    },
    "elixir-ls": {
        "disabled": True
    },
    "zls": {
        "disabled": True
    },
    "csharp": {
        "disabled": True
    },
    "vue" : {
        "disabled": True
    },
    "rust" : {
        "disabled": True
    },
    "clangd": {
        "disabled": True
    },
}

# https://opencode.ai/docs/agents/#available-tools
OPENCODE_DEFAULT_TOOLS = [
    "write", 
    "edit",
    "read",
    "grep",
    "glob",
    "list",
    "patch"
]

OPENCODE_DEFAULT_MCP =  {
    "gkg-mcp": {
      "type": "local",
      "command": ["bun", "x", "my-mcp-command"],
      "enabled": True,
      "environment": {
        "MY_ENV_VAR": "my_env_var_value"
      } 
    }
}

@dataclass
class OpenCodeConfig:
    model: str = OPENCODE_DEFAULT_MODEL
    description: str = OPENCODE_DEFAULT_BUILD_AGENT_DESCRIPTION
    prompt: str = OPENCODE_DEFAULT_PROMPT
    tools: list[str] = field(default_factory=lambda: OPENCODE_DEFAULT_TOOLS.copy())
    mcp: Optional[dict] = field(default_factory=lambda: OPENCODE_DEFAULT_MCP.copy())

    def to_json(self, use_gkg: bool = False):
        mcp_tools = { "gkg-mcp*": True } if use_gkg else {}
        return json.dumps({
            "$schema": "https://opencode.ai/config.json",
            "agent": {
                "build": {
                    "description": self.description,
                    "mode": "primary",
                    "model": self.model,
                    "prompt": self.prompt,
                    "tools": { tool : True for tool in set(self.tools) } | mcp_tools
                }
            },
            "permission": { tool : "allow" for tool in set(self.tools) if tool in OPENCODE_MUTATING_TOOLS },
            "mcp": self.mcp,
            "lsp": OPENCODE_DEFAULT_LSP_SETTINGS
        }, indent=4)

# if __name__ == "__main__":
#     config = OpenCodeConfig(tools=["write", "edit"])
#     print(config.to_json())