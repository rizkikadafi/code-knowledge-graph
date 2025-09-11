import orjson

from opencode.opencode import OpencodeRunSessionData
from constants import SESSION_DATA_PATH, SWEBENCH_REPORT_DIR

def generate_report():
    with open(SESSION_DATA_PATH, "r") as f:
        session_data = [dict(orjson.loads(line)) for line in f.readlines()]
    session_data = [OpencodeRunSessionData.from_dict(session) for session in session_data]
    for session in session_data:
        messages = session.messages
        print(len(messages))

    # with open(SWEBENCH_REPORT_DIR / "report.json", "r") as f:
    #     json.dump(metrics, f, indent=4)