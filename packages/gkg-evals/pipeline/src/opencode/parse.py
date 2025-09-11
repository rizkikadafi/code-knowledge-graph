# PORT OF https://github.com/sst/opencode/blob/dev/packages/opencode/src/session/message-v2.ts

from typing import Dict, Any, List
from opencode.models import SessionData, AssistantMessage, UserMessage, MessagePart, StepFinishPart, Tokens, CacheTokens

# Helper functions for parsing

def parse_session_data(json_data: Dict[str, Any]) -> SessionData:
    """
    Parse the metrics.jsonl data into a SessionData object.
    
    Args:
        json_data: Raw JSON data from the metrics file
        
    Returns:
        SessionData: Parsed metrics object
    """
    return SessionData.model_validate(json_data)

def extract_assistant_messages(metrics: SessionData) -> List[AssistantMessage]:
    """
    Extract all assistant messages from the metrics.
    
    Args:
        metrics: Parsed SessionData object
        
    Returns:
        List[AssistantMessage]: List of assistant messages found
    """
    assistant_messages = []
    for item in metrics.metrics.get("messages", []):
        if isinstance(item, AssistantMessage):
            assistant_messages.append(item)
    
    return assistant_messages


def extract_user_messages(metrics: SessionData) -> List[UserMessage]:
    """
    Extract all user messages from the metrics.
    
    Args:
        metrics: Parsed SessionData object
        
    Returns:
        List[UserMessage]: List of user messages found
    """
    user_messages = []
    
    for item in metrics.metrics.get("messages", []):
        if isinstance(item, UserMessage):
            user_messages.append(item)
    
    return user_messages


def extract_parts(metrics: SessionData) -> List[MessagePart]:
    """
    Extract all message parts (non-message objects) from the metrics.
    
    Args:
        metrics: Parsed SessionData object
        
    Returns:
        List[MessagePart]: List of message parts found
    """
    parts = []
    
    for item in metrics.metrics.get("messages", []):
        if not isinstance(item, (AssistantMessage, UserMessage)):
            parts.append(item)
    
    return parts



def calculate_total_cost(metrics: SessionData) -> float:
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


def calculate_total_tokens(metrics: SessionData) -> Tokens:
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


def get_session_statistics(metrics: SessionData) -> Dict[str, Any]:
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
            ],
            "total_duration_ms": sum(msg.time.completed - msg.time.created for msg in assistant_messages if msg.time.completed),
        }
    }
