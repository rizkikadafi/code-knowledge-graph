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

from dataclasses import dataclass
from pydantic import BaseModel, Field, ConfigDict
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
    metrics: Dict[str, List[MessageOrPart]]  # "messages" key contains mixed message objects and parts

@dataclass
class OpencodeRunSessionData:
    session_id: str
    messages: list[MessageOrPart]

    def to_dict(self):
        return {"session_id": self.session_id, "messages": self.messages}

    @classmethod
    def from_dict(cls, d: dict):
        return cls(session_id=d.get("session_id"), messages=d.get("messages"))