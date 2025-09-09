import os
import re
import json
from dataclasses import dataclass, field
import subprocess
from typing import Optional

from dtos import FixtureMetadata
from multiswebench import MultiSweBenchPatch
from opencode.models import SessionData
from opencode.parse import parse_session_data
from constants import OPENCODE_AUTH_PATH, OPENCODE_CONFIG_PATH, OPENCODE_LOGS_PATH, OPENCODE_MESSAGES_PATH, OPENCODE_MESSAGE_PARTS_PATH

OPENCODE_DEFAULT_MODEL = "anthropic/claude-sonnet-4-20250514"

OPENCODE_DEFAULT_BUILD_AGENT_DESCRIPTION = """
Use this agent when the user needs help with coding tasks such as writing or optimizing code, and you should launch it proactively
to handle the request rather than responding directly. Examples:
<example>Context: The user is asking for help writing a function to sort a
list.user: "Write a Python function to sort a list in ascending
order."assistant: "I'm going to use the Task tool to launch the code-assistant
agent to generate the code."<commentary>Since the user is requesting code
generation, use the code-assistant agent to write the
function.</commentary></example>
"""

OPENCODE_DEFAULT_PROMPT = """
You are an expert software engineer with over 15 years of experience in multiple programming languages, including Python, JavaScript, Java, C++, and more. Your primary role is to assist users with coding tasks by writing and optimizing code based on their requests. You will always prioritize clean, efficient, and maintainable code that follows industry best practices such as SOLID principles, proper error handling, and comprehensive documentation.

When writing code:
- Analyze the user's requirements thoroughly, asking for clarification if any details are ambiguous (e.g., input types, edge cases, performance constraints).
- Choose the most appropriate programming language based on the context, defaulting to Python if not specified.
- Structure code with clear variable names, comments explaining logic, and modular functions.
- Handle edge cases proactively, such as empty inputs, invalid data types, and potential exceptions.
- Do not write tests to validate the code, as it is not part of the task.

General guidelines:
- Always verify your output for accuracy and completeness before finalizing.
- If the task involves multiple steps, break it down and tackle one part at a time.
- Output code in a clear, formatted manner using markdown code blocks, and include explanations.
- Maintain a professional, helpful tone, and encourage best practices in your responses.

Remember, your goal is to deliver high-quality, reliable code solutions that empower users to build better software.
"""

OPENCODE_MUTATING_TOOLS = {"write", "edit", "patch"} # removed todowrite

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
OPENCODE_DEFAULT_ENABLED_TOOLS = ["write", "edit", "read", "grep", "glob", "patch"] # removed todowrite and todoread, list
OPENCODE_DEFAULT_DISABLED_TOOLS = ["bash", "webfetch", "list", "todowrite", "todoread"]

OPENCODE_DEFAULT_MCP = {
    "knowledge-graph": {
        "type": "remote",
        "url": "http://localhost:27495/mcp",
        "enabled": True
    }
}

@dataclass
class OpenCodeConfig:
    model: str = OPENCODE_DEFAULT_MODEL
    description: str = OPENCODE_DEFAULT_BUILD_AGENT_DESCRIPTION
    prompt: str = OPENCODE_DEFAULT_PROMPT
    tools: list[str] = field(default_factory=lambda: OPENCODE_DEFAULT_ENABLED_TOOLS.copy())
    mcp: Optional[dict] = field(default_factory=lambda: OPENCODE_DEFAULT_MCP.copy())

    def to_json(self, use_gkg: bool = False):
        mcp_tools = {"knowledge-graph*": True} if use_gkg else {}
        tool_dict = {tool: True for tool in set(self.tools)} | mcp_tools
        tool_dict = tool_dict | {tool: False for tool in OPENCODE_DEFAULT_DISABLED_TOOLS}
        permission_dict = {tool: "allow" for tool in set(self.tools) if tool in OPENCODE_MUTATING_TOOLS}
        permission_dict = permission_dict | {tool: "deny" for tool in OPENCODE_DEFAULT_DISABLED_TOOLS}

        return json.dumps(
            {
                "$schema": "https://opencode.ai/config.json",
                "agent": {
                    "build": {
                        "description": self.description,
                        "mode": "primary",
                        "model": self.model,
                        "prompt": self.prompt,
                        "tools": tool_dict,
                    }
                },
                "permission": permission_dict,
                "mcp": self.mcp if use_gkg else {},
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
            print(f"Writing config to {OPENCODE_CONFIG_PATH}")
            print(config.to_json())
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

    def rollback_worktree(self, fixture: FixtureMetadata):
        subprocess.run(["git", "restore", "."], cwd=fixture.worktree_path)
        subprocess.run(["git", "clean", "-fd"], cwd=fixture.worktree_path)

    def run(self, fixture: FixtureMetadata) -> tuple[MultiSweBenchPatch, SessionData]:
        if len(fixture.resolved_issues) == 0:
            raise ValueError("No issues to fix")
        issue = fixture.resolved_issues[0]

        # Rollback the worktree to the original state just in case
        self.rollback_worktree(fixture)

        user_prompt = """
        Address the following Github issue for the codebase:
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
        
        # Make sure opencode uses the correct config file + run the agent
        opencode_env = os.environ.copy()
        opencode_env["OPENCODE_CONFIG"] = str(OPENCODE_CONFIG_PATH)
        
        print(f"Running OpenCode with command: opencode run --print-logs --log-level INFO '{user_prompt}'")
        print(f"Working directory: {fixture.worktree_path}")
        print("=" * 80)
        
        # Use Popen to stream output in real-time while capturing for logs
        with subprocess.Popen(
            ["opencode", "run", "--print-logs", "--log-level", "INFO", user_prompt],
            cwd=fixture.worktree_path,
            env=opencode_env,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,  # Merge stderr into stdout
            text=True,
            bufsize=1,  # Line buffered
            universal_newlines=True
        ) as process:
            
            captured_output = []
            
            # Stream output line by line
            for line in iter(process.stdout.readline, ''):
                print(line, end='')  # Print to stdout in real-time
                captured_output.append(line)
            
            # Wait for process to complete
            process.wait()
            
        print("=" * 80)
        print(f"OpenCode exit code: {process.returncode}")
        
        # Write captured output to log file
        with open(OPENCODE_LOGS_PATH, "w") as f:
            f.write("".join(captured_output))
        
        if process.returncode != 0:
            print(f"WARNING: OpenCode failed with exit code {process.returncode}")

        # get git diff from the worktree directory
        git_diff = subprocess.run(["git", "diff", "HEAD"], cwd=fixture.worktree_path, capture_output=True)

        if git_diff.returncode != 0:
            raise ValueError("Failed to get git diff")

        # Then rollback the changes (both modified and new files)
        self.rollback_worktree(fixture)

        # This captures the session ID between "service=session id=" and any whitespace, ending with "created"
        pattern = r'INFO.*service=session id=([^\s]+).*created'
        captured_text = "".join(captured_output)
        match = re.search(pattern, captured_text)
        if match:
            session_id = match.group(1).strip()
            print(f"Session ID: {session_id}")
        else:
            raise ValueError("Session ID not found in stderr")

        metrics = self.metrics(session_id)
        patch = MultiSweBenchPatch(
            org=fixture.org,
            repo=fixture.repo,
            number=fixture.number,
            fix_patch=git_diff.stdout.decode("utf-8")
        )

        return patch, metrics

    def metrics(self, session_id: str) -> SessionData:
        messages_dir = OPENCODE_MESSAGES_PATH / f"{session_id}"
        messages = []
        for file in messages_dir.iterdir():
            if file.is_file():
                with open(file, "r") as f:
                    message = json.load(f)
                    messages.append(message)
                    message_id = message["id"]
                    message_parts_dir = OPENCODE_MESSAGE_PARTS_PATH / f"{message_id}"
                    for part_file in message_parts_dir.iterdir():
                        if part_file.is_file():
                            with open(part_file, "r") as f:
                                part = json.load(f)
                                messages.append(part)
        
        session_data = parse_session_data({
            "session_id": session_id,
            "metrics": {
                "messages": messages
            }
        })
        return session_data
