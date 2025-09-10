import os
import re
import json
from dataclasses import dataclass, field
import subprocess
from typing import Optional
import time

from dtos import FixtureMetadata
from multiswebench import MultiSweBenchPatch
from opencode.models import SessionData
from opencode.parse import parse_session_data
from constants import OPENCODE_AUTH_PATH, OPENCODE_CONFIG_PATH, OPENCODE_LOGS_PATH, OPENCODE_MESSAGES_PATH, OPENCODE_MESSAGE_PARTS_PATH

OPENCODE_DEFAULT_MODEL = "anthropic/claude-sonnet-4-20250514"
OPENCODE_MAX_TIME = 240
OPENCODE_TIME_ELAPSED_DEBOUNCE = 5

OPENCODE_DEFAULT_BUILD_AGENT_DESCRIPTION = """
Use this agent when the user provides a GitHub issue that requires code implementation or bug fixes. Launch this agent proactively
to analyze the issue and implement a solution rather than responding directly. Examples:
<example>Context: The user provides a GitHub issue requesting a new API method.
user: "Address the following Github issue: [FEATURE] Need new interface: JSON.parseObject(String, Type, JSONReader.Context)"
assistant: "I'm going to use the Task tool to launch the code-assistant agent to implement the requested interface."
<commentary>Since the user is providing a GitHub issue requiring code implementation, use the code-assistant agent to implement the solution.</commentary></example>
"""

OPENCODE_DEFAULT_PROMPT = """
You are an expert software engineer with over 15 years of experience in multiple programming languages, including Python, JavaScript, Java, C++, and more. You specialize in rapid GitHub issue resolution. Your primary role is to analyze GitHub issue titles and descriptions, then implement concise, working solutions efficiently.

When addressing GitHub issues:
- Read the issue title and description carefully to understand the exact requirement or bug
- You don't have access to other issues, other branches, or any other github information, please avoid looking there.
- Identify the specific files and code sections that need modification based on the issue context
- Implement the minimal viable solution that directly addresses the stated problem
- Focus on only on the core functionality requested without over-engineering
- Never edit test files, or add, or modify any test files.

Critical guidelines for issue resolution:
- Modify code as quickly as possible, spending too much time on research will not help you.
- Give up as quickly as possible, if you are stuck for too long, stop working on the issue.
- Be extremely time-efficient - implement only what's necessary to resolve the issue
- Never attempt to execute the code or create new files, only write to existing files.
- When using tools, be as specific as possible regarding their inputs, especially for read, grep, and glob.
- Do not add tests, extensive comments, or documentation unless explicitly requested in the issue
- Do not ask for clarification - work with the information provided in the issue
- Prioritize working code over perfect code - the solution should function correctly but be minimal
- If the issue provides specific implementation suggestions or code snippets, follow them closely
- Make targeted changes rather than broad refactoring unless the issue specifically requests it
- Never utter the phrase "create a file" or "create a test", or anything related to file creation or text extension.

Technical approach:
- Use only the most appropriate tools to locate relevant code (grep, read, etc.)
- Use as few tools as possible to complete your objective, it is extremely time-sensitive.
- Make precise edits that address the issue requirements
- Verify your changes solve the described problem
- If you encounter ambiguity, choose the most straightforward interpretation
- If you find yourself in a loop or stuck, implement the best solution you can and stop working on the issue.

Your goal is to deliver fast, functional solutions that resolve GitHub issues with minimal overhead and maximum efficiency.
"""

OPENCODE_MUTATING_TOOLS = {"edit", "patch"} # removed todowrite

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
OPENCODE_DEFAULT_ENABLED_TOOLS = ["edit", "read", "grep", "glob", "patch"] # removed todowrite and todoread, list, write
OPENCODE_DEFAULT_DISABLED_TOOLS = ["write", "bash", "webfetch", "list", "todowrite", "todoread"]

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
                        "max_tokens": 8192,
                    }
                },
                "permission": permission_dict,
                "mcp": self.mcp if use_gkg else {},
                "lsp": OPENCODE_DEFAULT_LSP_SETTINGS,
            },
            indent=4,
        )

class Opencode:
    def __init__(self, logs_stdout: bool = False):
        self.setup_config()
        self.setup_auth()
        self.logs_stdout = logs_stdout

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

    def capture_session_id(self, line: str) -> str:
        pattern = r'INFO.*service=session id=([^\s]+).*created'
        match = re.search(pattern, line)
        if match:
            return match.group(1).strip()
        return None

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
        start_time = time.time()
        session_id = None
        last_time_print = 0  # Track when we last printed elapsed time
        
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
                time_elapsed = time.time() - start_time
                if not session_id:
                    session_id = self.capture_session_id(line)
                    if session_id:
                        print(f"Captured Session ID: {session_id}")
                
                # Print elapsed time every 5 seconds
                if time_elapsed - last_time_print >= OPENCODE_TIME_ELAPSED_DEBOUNCE and self.logs_stdout:
                    print(f"[TIME] Elapsed: {time_elapsed:.1f} seconds")
                    last_time_print = time_elapsed
                
                if line.strip().startswith("INFO"):
                    continue
                if self.logs_stdout:
                    print(line, end='')  # Print to stdout in real-time
                if time_elapsed > OPENCODE_MAX_TIME:
                    process.kill()
                    print(f"OpenCode killed after {time_elapsed} seconds, due to timeout")
                    break
                captured_output.append(line)
            
            # Wait for process to complete
            process.wait()
            
        print("=" * 80)
        print(f"[TIME] Total elapsed: {time.time() - start_time} seconds")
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

        if session_id is None:
            raise ValueError("Session ID not found")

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
