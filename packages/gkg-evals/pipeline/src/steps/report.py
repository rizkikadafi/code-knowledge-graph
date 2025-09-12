import json
from typing import List, Dict, Any

from utils import TomlConfig
# from src.opencode.opencode import OpencodeRunSessionData
# from src.opencode.models import AssistantMessage, StepFinishPart, Tokens, CacheTokens, MessageOrPart
# from src.opencode.models import extract_assistant_messages, extract_user_messages, extract_parts

import orjson

from src.constants import SESSION_DATA_PATH, SWEBENCH_REPORT_DIR

def generate_report(toml_config: TomlConfig):
    pass
    # with open(SESSION_DATA_PATH, "r") as f:
    #     session_data = [dict(orjson.loads(line)) for line in f.readlines()]
    # session_data = [OpencodeRunSessionData.from_dict(session) for session in session_data]
    # for session in session_data:
    #     report = get_session_statistics(session)
    #     print(json.dumps(report, indent=4))

    # with open(SWEBENCH_REPORT_DIR / "report.json", "r") as f:
    #     json.dump(metrics, f, indent=4)