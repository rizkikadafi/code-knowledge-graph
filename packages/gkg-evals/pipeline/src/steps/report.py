import orjson

from opencode.opencode import OpencodeRunSessionData
from constants import SESSION_DATA_PATH, SWEBENCH_REPORT_DIR

def generate_report():
    with open(SESSION_DATA_PATH, "r") as f:
        session_data = dict(orjson.loads(f.read()))
    print(session_data.keys())

    # with open(SWEBENCH_REPORT_DIR / "report.json", "r") as f:
    #     json.dump(metrics, f, indent=4)