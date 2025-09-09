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

from pydantic import BaseModel, Field
from typing import Optional, Union, List, Dict, Any, Literal
from datetime import datetime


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
    id: str
    session_id: Optional[str] = Field(alias="sessionID", default=None)
    message_id: Optional[str] = Field(alias="messageID", default=None)

    class Config:
        populate_by_name = True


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

    class Config:
        populate_by_name = True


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
    id: str
    role: Literal["user"]
    session_id: str = Field(alias="sessionID")
    time: MessageTime

    class Config:
        populate_by_name = True


class AssistantMessage(BaseModel):
    """Assistant message information"""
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

    class Config:
        populate_by_name = True


MessageInfo = Union[UserMessage, AssistantMessage]

# The messages array contains both message objects AND part objects
MessageOrPart = Union[UserMessage, AssistantMessage, MessagePart]


class SessionMetrics(BaseModel):
    """Complete session metrics structure"""
    session_id: str
    metrics: Dict[str, List[MessageOrPart]]  # "messages" key contains mixed message objects and parts

    class Config:
        populate_by_name = True


# Helper functions for parsing

def parse_metrics_jsonl(json_data: Dict[str, Any]) -> SessionMetrics:
    """
    Parse the metrics.jsonl data into a SessionMetrics object.
    
    Args:
        json_data: Raw JSON data from the metrics file
        
    Returns:
        SessionMetrics: Parsed metrics object
    """
    return SessionMetrics.model_validate(json_data)


def parse_message_part(part_data: Dict[str, Any]) -> MessagePart:
    """
    Parse individual message part data.
    
    Args:
        part_data: Raw part data dictionary
        
    Returns:
        MessagePart: Parsed message part
    """
    part_type = part_data.get("type")
    
    if part_type == "text":
        return TextPart.model_validate(part_data)
    elif part_type == "reasoning":
        return ReasoningPart.model_validate(part_data)
    elif part_type == "tool":
        return ToolPart.model_validate(part_data)
    elif part_type == "step-start":
        return StepStartPart.model_validate(part_data)
    elif part_type == "step-finish":
        return StepFinishPart.model_validate(part_data)
    elif part_type == "file":
        return FilePart.model_validate(part_data)
    elif part_type == "agent":
        return AgentPart.model_validate(part_data)
    elif part_type == "snapshot":
        return SnapshotPart.model_validate(part_data)
    elif part_type == "patch":
        return PatchPart.model_validate(part_data)
    else:
        raise ValueError(f"Unknown part type: {part_type}")


def extract_assistant_messages(metrics: SessionMetrics) -> List[AssistantMessage]:
    """
    Extract all assistant messages from the metrics.
    
    Args:
        metrics: Parsed SessionMetrics object
        
    Returns:
        List[AssistantMessage]: List of assistant messages found
    """
    assistant_messages = []
    
    for item in metrics.metrics.get("messages", []):
        if isinstance(item, AssistantMessage):
            assistant_messages.append(item)
    
    return assistant_messages


def extract_user_messages(metrics: SessionMetrics) -> List[UserMessage]:
    """
    Extract all user messages from the metrics.
    
    Args:
        metrics: Parsed SessionMetrics object
        
    Returns:
        List[UserMessage]: List of user messages found
    """
    user_messages = []
    
    for item in metrics.metrics.get("messages", []):
        if isinstance(item, UserMessage):
            user_messages.append(item)
    
    return user_messages


def extract_parts(metrics: SessionMetrics) -> List[MessagePart]:
    """
    Extract all message parts (non-message objects) from the metrics.
    
    Args:
        metrics: Parsed SessionMetrics object
        
    Returns:
        List[MessagePart]: List of message parts found
    """
    parts = []
    
    for item in metrics.metrics.get("messages", []):
        if not isinstance(item, (AssistantMessage, UserMessage)):
            parts.append(item)
    
    return parts


def calculate_total_cost(metrics: SessionMetrics) -> float:
    """
    Calculate the total cost from all assistant messages and step-finish parts.
    
    Args:
        metrics: Parsed SessionMetrics object
        
    Returns:
        float: Total cost
    """
    total_cost = 0.0
    
    for item in metrics.metrics.get("messages", []):
        if isinstance(item, AssistantMessage):
            total_cost += item.cost
        elif isinstance(item, StepFinishPart):
            total_cost += item.cost
    
    return total_cost


def calculate_total_tokens(metrics: SessionMetrics) -> Tokens:
    """
    Calculate the total token usage from all assistant messages and step-finish parts.
    
    Args:
        metrics: Parsed SessionMetrics object
        
    Returns:
        Tokens: Aggregated token usage
    """
    total_input = 0
    total_output = 0
    total_reasoning = 0
    total_cache_read = 0
    total_cache_write = 0
    
    for item in metrics.metrics.get("messages", []):
        if isinstance(item, AssistantMessage):
            total_input += item.tokens.input
            total_output += item.tokens.output
            total_reasoning += item.tokens.reasoning
            total_cache_read += item.tokens.cache.read
            total_cache_write += item.tokens.cache.write
        elif isinstance(item, StepFinishPart):
            total_input += item.tokens.input
            total_output += item.tokens.output
            total_reasoning += item.tokens.reasoning
            total_cache_read += item.tokens.cache.read
            total_cache_write += item.tokens.cache.write
    
    return Tokens(
        input=total_input,
        output=total_output,
        reasoning=total_reasoning,
        cache=CacheTokens(read=total_cache_read, write=total_cache_write)
    )


def get_session_statistics(metrics: SessionMetrics) -> Dict[str, Any]:
    """
    Get comprehensive statistics about a session.
    
    Args:
        metrics: Parsed SessionMetrics object
        
    Returns:
        Dict[str, Any]: Dictionary containing various statistics
    """
    assistant_messages = extract_assistant_messages(metrics)
    user_messages = extract_user_messages(metrics)
    parts = extract_parts(metrics)
    
    # Count parts by type
    part_counts = {}
    for part in parts:
        part_type = getattr(part, 'type', 'unknown')
        part_counts[part_type] = part_counts.get(part_type, 0) + 1
    
    # Count tool usage
    tool_counts = {}
    for part in parts:
        if hasattr(part, 'type') and part.type == 'tool':
            tool_name = getattr(part, 'tool', 'unknown')
            tool_counts[tool_name] = tool_counts.get(tool_name, 0) + 1
    
    total_cost = calculate_total_cost(metrics)
    total_tokens = calculate_total_tokens(metrics)
    
    return {
        "session_id": metrics.session_id,
        "counts": {
            "total_items": len(metrics.metrics.get("messages", [])),
            "assistant_messages": len(assistant_messages),
            "user_messages": len(user_messages),
            "message_parts": len(parts),
            "parts_by_type": part_counts,
            "tools_used": tool_counts,
        },
        "cost": {
            "total": total_cost,
            "per_message": total_cost / max(len(assistant_messages), 1),
        },
        "tokens": {
            "input": total_tokens.input,
            "output": total_tokens.output,
            "reasoning": total_tokens.reasoning,
            "cache_read": total_tokens.cache.read,
            "cache_write": total_tokens.cache.write,
            "total": total_tokens.input + total_tokens.output + total_tokens.reasoning,
        },
        "timing": {
            "assistant_messages_with_timing": [
                {
                    "id": msg.id,
                    "created": msg.time.created,
                    "completed": msg.time.completed,
                    "duration_ms": (msg.time.completed - msg.time.created) if msg.time.completed else None,
                }
                for msg in assistant_messages
            ]
        }
    }
