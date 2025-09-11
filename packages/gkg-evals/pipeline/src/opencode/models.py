# PORT OF https://github.com/sst/opencode/blob/dev/packages/opencode/src/session/message-v2.ts

"""
Pydantic models for parsing metrics.jsonl data structure.
Based on the TypeScript MessageV2 schema.

Example usage:
    ```python
    import json
    from metrics_models import parse_metrics_jsonl, extract_assistant_messages, calculate_total_cost
    
    # Load the metrics file
    with open('metrics.jsonl', 'r') as f:
        data = json.load(f)
    
    # Parse into Pydantic models
    metrics = parse_metrics_jsonl(data)
    
    # Extract specific information
    assistant_messages = extract_assistant_messages(metrics)
    total_cost = calculate_total_cost(metrics)
    
    print(f"Session: {metrics.session_id}")
    print(f"Assistant messages: {len(assistant_messages)}")
    print(f"Total cost: ${total_cost:.4f}")
    ```

The metrics.jsonl structure contains:
- session_id: String identifier for the session
- metrics.messages: Mixed array containing:
  - Message objects (with 'role' field): AssistantMessage or UserMessage
  - Part objects (with 'type' field): Various MessagePart types like TextPart, ToolPart, etc.
"""

from pydantic import BaseModel, Field, ConfigDict, field_validator
from typing import Optional, Union, List, Dict, Any, Literal


class CacheTokens(BaseModel):
    """Cache token counts"""
    read: int
    write: int


class Tokens(BaseModel):
    """Token usage information"""
    input: int
    output: int
    reasoning: int
    cache: CacheTokens


class TimeInfo(BaseModel):
    """Time information for operations"""
    start: int
    end: Optional[int] = None


class MessageTime(BaseModel):
    """Message timing information"""
    created: int
    completed: Optional[int] = None


class PathInfo(BaseModel):
    """Path information for the message context"""
    cwd: str
    root: str


class ToolStatePending(BaseModel):
    """Tool state when pending"""
    status: Literal["pending"]


class ToolStateRunning(BaseModel):
    """Tool state when running"""
    status: Literal["running"]
    input: Dict[str, Any]
    title: Optional[str] = None
    metadata: Optional[Dict[str, Any]] = None
    time: Dict[str, int]  # Contains 'start' field


class ToolStateCompleted(BaseModel):
    """Tool state when completed"""
    status: Literal["completed"]
    input: Dict[str, Any]
    output: str
    title: str
    metadata: Dict[str, Any]
    time: Dict[str, int]  # Contains 'start' and 'end' fields


class ToolStateError(BaseModel):
    """Tool state when error occurred"""
    status: Literal["error"]
    input: Dict[str, Any]
    error: str
    metadata: Optional[Dict[str, Any]] = None
    time: Dict[str, int]  # Contains 'start' and 'end' fields


ToolState = Union[ToolStatePending, ToolStateRunning, ToolStateCompleted, ToolStateError]


class PartBase(BaseModel):
    """Base class for all message parts"""
    model_config = ConfigDict(populate_by_name=True)
    
    id: str
    session_id: Optional[str] = Field(alias="sessionID", default=None)
    message_id: Optional[str] = Field(alias="messageID", default=None)


class TextPart(PartBase):
    """Text content part"""
    type: Literal["text"]
    text: str
    synthetic: Optional[bool] = None
    time: Optional[TimeInfo] = None


class ReasoningPart(PartBase):
    """Reasoning content part"""
    type: Literal["reasoning"]
    text: str
    metadata: Optional[Dict[str, Any]] = None
    time: TimeInfo


class ToolPart(PartBase):
    """Tool invocation part"""
    type: Literal["tool"]
    call_id: str = Field(alias="callID")
    tool: str
    state: ToolState


class StepStartPart(PartBase):
    """Step start marker part"""
    type: Literal["step-start"]


class StepFinishPart(PartBase):
    """Step finish marker part with metrics"""
    type: Literal["step-finish"]
    cost: float
    tokens: Tokens


class FilePartSourceText(BaseModel):
    """Text content within a file source"""
    value: str
    start: int
    end: int


class LSPRange(BaseModel):
    """LSP Range information"""
    start: Dict[str, int]  # line and character
    end: Dict[str, int]    # line and character


class FileSource(BaseModel):
    """File-based source information"""
    type: Literal["file"]
    path: str
    text: FilePartSourceText


class SymbolSource(BaseModel):
    """Symbol-based source information"""
    type: Literal["symbol"]
    path: str
    range: LSPRange
    name: str
    kind: int
    text: FilePartSourceText


FilePartSource = Union[FileSource, SymbolSource]


class FilePart(PartBase):
    """File attachment part"""
    type: Literal["file"]
    mime: str
    filename: Optional[str] = None
    url: str
    source: Optional[FilePartSource] = None


class AgentPart(PartBase):
    """Agent-generated content part"""
    type: Literal["agent"]
    name: str
    source: Optional[FilePartSourceText] = None


class SnapshotPart(PartBase):
    """Snapshot part"""
    type: Literal["snapshot"]
    snapshot: str


class PatchPart(PartBase):
    """Patch part"""
    type: Literal["patch"]
    hash: str
    files: List[str]


MessagePart = Union[
    TextPart,
    ReasoningPart,
    ToolPart,
    StepStartPart,
    StepFinishPart,
    FilePart,
    AgentPart,
    SnapshotPart,
    PatchPart,
]


class AuthError(BaseModel):
    """Authentication error"""
    name: Literal["ProviderAuthError"]
    data: Dict[str, str]  # Contains providerID and message


class OutputLengthError(BaseModel):
    """Output length error"""
    name: Literal["MessageOutputLengthError"]
    data: Dict[str, Any]


class AbortedError(BaseModel):
    """Aborted operation error"""
    name: Literal["MessageAbortedError"]
    data: Dict[str, Any]


class UnknownError(BaseModel):
    """Unknown error"""
    name: str
    data: Dict[str, Any]


MessageError = Union[AuthError, OutputLengthError, AbortedError, UnknownError]


class UserMessage(BaseModel):
    """User message information"""
    model_config = ConfigDict(populate_by_name=True)
    
    id: str
    role: Literal["user"]
    session_id: str = Field(alias="sessionID")
    time: MessageTime


class AssistantMessage(BaseModel):
    """Assistant message information"""
    model_config = ConfigDict(populate_by_name=True)
    
    id: str
    role: Literal["assistant"]
    session_id: str = Field(alias="sessionID")
    time: MessageTime
    error: Optional[MessageError] = None
    system: List[str]
    model_id: str = Field(alias="modelID")
    provider_id: str = Field(alias="providerID")
    mode: str
    path: PathInfo
    summary: Optional[bool] = None
    cost: float
    tokens: Tokens


MessageInfo = Union[UserMessage, AssistantMessage]

# The messages array contains both message objects AND part objects
MessageOrPart = Union[UserMessage, AssistantMessage, MessagePart]

class SessionData(BaseModel):
    """Complete session metrics structure"""
    model_config = ConfigDict(populate_by_name=True)
    
    session_id: str
    metrics: Dict[str, List[Dict[str, Any]]]  # Raw dict data that will be parsed
    
    @field_validator('metrics')
    @classmethod
    def parse_messages(cls, v):
        """Custom parser for the mixed messages array"""
        if 'messages' not in v:
            return v
            
        parsed_messages = []
        for item in v['messages']:
            if not isinstance(item, dict):
                parsed_messages.append(item)
                continue
                
            # Determine type based on presence of 'role' vs 'type' field
            if 'role' in item:
                # This is a message object
                if item['role'] == 'user':
                    parsed_messages.append(UserMessage.model_validate(item))
                elif item['role'] == 'assistant':
                    parsed_messages.append(AssistantMessage.model_validate(item))
                else:
                    parsed_messages.append(item)  # Unknown message type
            elif 'type' in item:
                # This is a message part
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
                        # Unknown part type - keep as raw dict
                        parsed_messages.append(item)
                except Exception as e:
                    # If parsing fails, keep as raw dict
                    parsed_messages.append(item)
            else:
                # No role or type field - keep as raw dict
                parsed_messages.append(item)
        
        return {'messages': parsed_messages}




# # Fake test data for SessionData serialization testing
# FAKE_SESSION_DATA = SessionData(
#     session_id="test-session-12345",
#     metrics={
#         "messages": [
#             # User message
#             UserMessage(
#                 id="user-msg-1",
#                 role="user",
#                 session_id="test-session-12345",
#                 time=MessageTime(
#                     created=1693939200000,  # Unix timestamp in ms
#                     completed=1693939201000
#                 )
#             ),
            
#             # Text part from user
#             TextPart(
#                 id="text-part-1",
#                 type="text",
#                 session_id="test-session-12345",
#                 message_id="user-msg-1",
#                 text="Please help me fix this bug in my Python code",
#                 synthetic=False,
#                 time=TimeInfo(start=1693939200100, end=1693939200150)
#             ),
            
#             # File part attached by user
#             FilePart(
#                 id="file-part-1",
#                 type="file",
#                 session_id="test-session-12345",
#                 message_id="user-msg-1",
#                 mime="text/python",
#                 filename="buggy_code.py",
#                 url="file://buggy_code.py",
#                 source=FileSource(
#                     type="file",
#                     path="/workspace/buggy_code.py",
#                     text=FilePartSourceText(
#                         value="def broken_function():\n    return x + y",
#                         start=0,
#                         end=35
#                     )
#                 )
#             ),
            
#             # Assistant message
#             AssistantMessage(
#                 id="assistant-msg-1",
#                 role="assistant",
#                 session_id="test-session-12345",
#                 time=MessageTime(
#                     created=1693939202000,
#                     completed=1693939205000
#                 ),
#                 error=None,
#                 system=["You are a helpful coding assistant"],
#                 model_id="claude-3-5-sonnet-20241022",
#                 provider_id="anthropic",
#                 mode="chat",
#                 path=PathInfo(
#                     cwd="/workspace",
#                     root="/workspace"
#                 ),
#                 summary=False,
#                 cost=0.0025,
#                 tokens=Tokens(
#                     input=150,
#                     output=200,
#                     reasoning=50,
#                     cache=CacheTokens(read=100, write=0)
#                 )
#             ),
            
#             # Step start marker
#             StepStartPart(
#                 id="step-start-1",
#                 type="step-start",
#                 session_id="test-session-12345",
#                 message_id="assistant-msg-1"
#             ),
            
#             # Reasoning part
#             ReasoningPart(
#                 id="reasoning-1",
#                 type="reasoning",
#                 session_id="test-session-12345",
#                 message_id="assistant-msg-1",
#                 text="I need to analyze this code to identify the undefined variables x and y",
#                 metadata={"confidence": 0.95},
#                 time=TimeInfo(start=1693939202100, end=1693939202500)
#             ),
            
#             # Text response from assistant
#             TextPart(
#                 id="text-part-2",
#                 type="text",
#                 session_id="test-session-12345",
#                 message_id="assistant-msg-1",
#                 text="I can see the issue in your code. The variables `x` and `y` are not defined. Let me help you fix this.",
#                 synthetic=False,
#                 time=TimeInfo(start=1693939202600, end=1693939203000)
#             ),
            
#             # Tool part for code analysis
#             ToolPart(
#                 id="tool-part-1",
#                 type="tool",
#                 session_id="test-session-12345",
#                 message_id="assistant-msg-1",
#                 call_id="tool-call-123",
#                 tool="code_analyzer",
#                 state=ToolStateCompleted(
#                     status="completed",
#                     input={
#                         "code": "def broken_function():\n    return x + y",
#                         "language": "python"
#                     },
#                     output="Variables 'x' and 'y' are undefined in function scope",
#                     title="Code Analysis",
#                     metadata={
#                         "issues_found": 2,
#                         "severity": "error"
#                     },
#                     time={
#                         "start": 1693939203100,
#                         "end": 1693939203800
#                     }
#                 )
#             ),
            
#             # Agent part with suggested fix
#             AgentPart(
#                 id="agent-part-1",
#                 type="agent",
#                 session_id="test-session-12345",
#                 message_id="assistant-msg-1",
#                 name="code_fixer",
#                 source=FilePartSourceText(
#                     value="def fixed_function(x, y):\n    return x + y",
#                     start=0,
#                     end=38
#                 )
#             ),
            
#             # Step finish with cost and token info
#             StepFinishPart(
#                 id="step-finish-1",
#                 type="step-finish",
#                 session_id="test-session-12345",
#                 message_id="assistant-msg-1",
#                 cost=0.0025,
#                 tokens=Tokens(
#                     input=150,
#                     output=200,
#                     reasoning=50,
#                     cache=CacheTokens(read=100, write=0)
#                 )
#             ),
            
#             # Snapshot part
#             SnapshotPart(
#                 id="snapshot-1",
#                 type="snapshot",
#                 session_id="test-session-12345",
#                 message_id="assistant-msg-1",
#                 snapshot="workspace_state_after_fix"
#             ),
            
#             # Patch part showing the changes
#             PatchPart(
#                 id="patch-1",
#                 type="patch",
#                 session_id="test-session-12345",
#                 message_id="assistant-msg-1",
#                 hash="abc123def456",
#                 files=["/workspace/buggy_code.py"]
#             )
#         ]
#     }
# )