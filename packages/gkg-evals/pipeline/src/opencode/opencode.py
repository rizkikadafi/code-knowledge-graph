import os
import re
import json
import time
import subprocess
from typing import Optional
from dataclasses import dataclass, field

from harness.swe_bench import SweBenchFixtureMetadata, SweBenchPatch
from steps.download import rollback_worktree
from opencode.models import SessionData, MessageOrPart, UserMessage, AssistantMessage, TextPart, ReasoningPart, ToolPart, StepStartPart, StepFinishPart, FilePart, AgentPart, SnapshotPart, PatchPart
from opencode.parse import parse_session_data
from opencode.prompts import OPENCODE_DEFAULT_SWE_BENCH_AGENT_DESCRIPTION, OPENCODE_DEFAULT_SWE_BENCH_PROMPT

from constants import OPENCODE_AUTH_PATH, OPENCODE_CONFIG_PATH, OPENCODE_LOGS_PATH, OPENCODE_MESSAGES_PATH, OPENCODE_MESSAGE_PARTS_PATH

# MultiSweBench
# from harness.multi_swe_bench import MultiSweBenchPatch, MultiSweBenchFixtureMetadata
# from opencode.prompts import OPENCODE_DEFAULT_MULTISWEBENCH_AGENT_DESCRIPTION, OPENCODE_DEFAULT_MULTISWEBENCH_PROMPT

OPENCODE_DEFAULT_MODEL = "anthropic/claude-sonnet-4-20250514"
OPENCODE_MAX_TIME = 240
OPENCODE_TIME_ELAPSED_DEBOUNCE = 5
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

# KG Purist Mode
OPENCODE_DEFAULT_USE_GKG = True
OPENCODE_DEFAULT_ENABLED_TOOLS_KG_ONLY = ["edit", "read"] # removed todowrite and todoread, list, write
OPENCODE_DEFAULT_DISABLED_TOOLS_KG_ONLY = ["write", "bash", "webfetch", "list", "todowrite", "todoread", "grep", "glob", "patch"]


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
    description: str = OPENCODE_DEFAULT_SWE_BENCH_AGENT_DESCRIPTION
    prompt: str = OPENCODE_DEFAULT_SWE_BENCH_PROMPT
    tools: list[str] = field(default_factory=lambda: OPENCODE_DEFAULT_ENABLED_TOOLS_KG_ONLY.copy())
    mcp: Optional[dict] = field(default_factory=lambda: OPENCODE_DEFAULT_MCP.copy())

    def to_json(self, use_gkg: bool = OPENCODE_DEFAULT_USE_GKG):
        mcp_tools = {"knowledge-graph*": True} if use_gkg else {}
        tool_dict = {tool: True for tool in set(self.tools)} | mcp_tools
        tool_dict = tool_dict | {tool: False for tool in OPENCODE_DEFAULT_DISABLED_TOOLS_KG_ONLY}
        permission_dict = {tool: "allow" for tool in set(self.tools) if tool in OPENCODE_MUTATING_TOOLS}
        permission_dict = permission_dict | {tool: "deny" for tool in OPENCODE_DEFAULT_DISABLED_TOOLS_KG_ONLY}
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

@dataclass
class OpencodeRunSessionData:
    session_id: str
    fixture: SweBenchFixtureMetadata
    patch : SweBenchPatch
    messages: list[MessageOrPart]

    def to_dict(self):
        serialized_messages = []
        for message in self.messages:
            if hasattr(message, 'model_dump'):
                serialized_messages.append(message.model_dump())
            else:
                serialized_messages.append(message)
        return {
            "session_id": self.session_id, 
            "fixture": self.fixture.to_dict(), 
            "patch": self.patch.to_dict(), 
            "messages": serialized_messages
        }

    @classmethod
    def from_dict(cls, d: dict):
        try:
            raw_messages = d.get("messages", [])
            parsed_messages = []
            
            for item in raw_messages:
                if not isinstance(item, dict):
                    parsed_messages.append(item)
                    continue
                    
                # Same logic as in SessionData's validator
                if 'role' in item:
                    if item['role'] == 'user':
                        parsed_messages.append(UserMessage.model_validate(item))
                    elif item['role'] == 'assistant':
                        parsed_messages.append(AssistantMessage.model_validate(item))
                    else:
                        parsed_messages.append(item)
                elif 'type' in item:
                    part_type = item['type']
                    try:
                        if part_type == 'text':
                            parsed_messages.append(TextPart.model_validate(item))
                        elif part_type == 'reasoning':
                            parsed_messages.append(ReasoningPart.model_validate(item))
                        elif part_type == 'tool':
                            parsed_messages.append(ToolPart.model_validate(item))
                        elif part_type == 'step-start':
                            parsed_messages.append(StepStartPart.model_validate(item))
                        elif part_type == 'step-finish':
                            parsed_messages.append(StepFinishPart.model_validate(item))
                        elif part_type == 'file':
                            parsed_messages.append(FilePart.model_validate(item))
                        elif part_type == 'agent':
                            parsed_messages.append(AgentPart.model_validate(item))
                        elif part_type == 'snapshot':
                            parsed_messages.append(SnapshotPart.model_validate(item))
                        elif part_type == 'patch':
                            parsed_messages.append(PatchPart.model_validate(item))
                        else:
                            parsed_messages.append(item)
                    except Exception:
                        parsed_messages.append(item)
                else:
                    parsed_messages.append(item)
            
            patch = SweBenchPatch.from_dict(d.get("patch"))
            fixture = SweBenchFixtureMetadata.from_dict(d.get("fixture"))
            
            return cls(
                session_id=d.get("session_id"), 
                fixture=fixture, 
                patch=patch, 
                messages=parsed_messages
            )
        except Exception as e:
            import traceback
            traceback.print_exc()
            raise e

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


    def capture_session_id(self, line: str) -> str:
        pattern = r'INFO.*service=session id=([^\s]+).*created'
        match = re.search(pattern, line)
        if match:
            return match.group(1).strip()
        return None

    def run(self, fixture: SweBenchFixtureMetadata) -> OpencodeRunSessionData:
        # if len(fixture.resolved_issues) == 0:
        #     raise ValueError("No issues to fix")
        # issue = fixture.resolved_issues[0]

        # Rollback the worktree to the original state just in case
        rollback_worktree(fixture)

        # user_prompt = """
        # Address the following Github issue for the codebase:
        # <issue>
        # <title>
        # {issue.title}
        # </title>
        # <description>
        # {issue.body}
        # </issue>
        # """.format(issue=issue)

        # SWE BENCH SPECIFIC PROMPT
        user_prompt = """
        Address the following problem statement for the codebase and implement the solution:
        <problem_statement>
        {problem_statement}
        </problem_statement>
        """.format(problem_statement=fixture.problem_statement)

        print(f"Running opencode for {fixture.org}/{fixture.repo}#{fixture.base_commit}")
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
        rollback_worktree(fixture)

        if session_id is None:
            raise ValueError("Session ID not found")

        metrics = self.metrics(session_id)
        patch = SweBenchPatch(
            instance_id=fixture.instance_id,
            model_patch=git_diff.stdout.decode("utf-8"),
            model_name_or_path=OPENCODE_DEFAULT_MODEL,
        )

        session_data = OpencodeRunSessionData(
            session_id=metrics.session_id,
            fixture=fixture,
            patch=patch,
            messages=metrics.metrics.get("messages", [])
        )
        return session_data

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
