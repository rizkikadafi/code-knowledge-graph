from src.utils import TomlConfig
from src.constants import ARCHIVE_DIR, SWEBENCH_REPORT_PATH, SESSION_DATA_PATH
from dataclasses import dataclass
from pathlib import Path
import json
import math
from src.opencode.opencode import OpencodeRunSessionData

PINNED_RUN = "2025-09-16--10:45:24"

@dataclass
class CrossRunMetadata:
    run_name: str 
    avg_duration_in_minutes: float
    avg_tokens: float
    tools_used: int
    tool_proportions: dict
    pass_rate: float
    timeout_rate: float
    tool_proportions_log: dict
    sum_log_proportions: float
    original_proportions: dict
    tools_used_dict: dict

    def pprint(self):
        print("--------------------------------")
        print(f"{self.run_name} pass rate: {self.pass_rate}%")
        print(f"{self.run_name} timeout rate: {self.timeout_rate}%")
        print(f"{self.run_name} avg duration: {self.avg_duration_in_minutes} minutes")
        print(f"{self.run_name} avg tokens: {self.avg_tokens} kTokens")
        print(f"{self.run_name}: {self.tools_used} tools used")
        print("Tool uses proportions (log10 scale for better visibility):")
        print(f"{self.run_name}: {json.dumps(self.tool_proportions, indent=4)}")
        print(f"{self.run_name}: {sum(self.tool_proportions.values())} sum log proportions")
        print("Tool uses proportions (original %):")
        print(f"{self.run_name}: {json.dumps(self.original_proportions, indent=4)}")
        print("--------------------------------")

def analyze_cross_run() -> dict[str, CrossRunMetadata]:
    archive_path = None
    for archive_dir in ARCHIVE_DIR.glob("*"):
        if archive_dir.name != PINNED_RUN:
            continue
        archive_path = archive_dir
        break
        
    cross_run_metadata = {}
    for archive_dir in archive_path.glob("*"):
        report_path = archive_dir / SWEBENCH_REPORT_PATH
        with open(report_path, "r") as f:
            report = json.load(f)
        session_data_path = archive_dir / SESSION_DATA_PATH
        with open(session_data_path, "r") as f:
            session_data = [json.loads(line) for line in f.readlines()]
            session_data = [OpencodeRunSessionData.from_dict(session) for session in session_data]
        timeout_rate = sum(1 for session in session_data if session.killed and session.killed_reason == "timeout") / len(session_data) * 100
        timeout_rate = round(timeout_rate, 1)
        swe_bench_internal_report = report["swe_bench_internal_report"]
        resolved_instances = swe_bench_internal_report["resolved_instances"]
        pass_rate = (resolved_instances / swe_bench_internal_report["total_instances"]) * 100
        pass_rate = round(pass_rate, 1)
        avg_stats = report["avg_stats"]
        avg_duration_in_minutes = avg_stats["timing"]["total_duration_ms"] / 1000 / 60
        avg_duration_in_minutes = round(avg_duration_in_minutes, 1)
        avg_tokens = round(sum(avg_stats["tokens"].values()) / 1000, 1)
        tools_used_dict = avg_stats["counts"]["tools_used"]
        # drop the invalid key
        if "invalid" in tools_used_dict:
            tools_used_dict.pop("invalid")
        tools_used = round(sum(tools_used_dict.values()), 1)
        # Calculate log-based proportions for better visualization of small values
        tool_proportions_log = {}
        for k, v in tools_used_dict.items():
            proportion = v / tools_used * 100
            # Use log10(proportion + 1) to handle 0 values and compress the scale
            log_proportion = math.log10(proportion + 1) if proportion > 0 else 0
            tool_proportions_log[k] = round(log_proportion, 3)

        sum_log_proportions = sum(tool_proportions_log.values())
        tool_proportions = {k: round(v / sum_log_proportions * 100, 1) for k, v in tool_proportions_log.items()}
        # Also keep original proportions for reference
        original_proportions = {k: round(v / tools_used * 100, 1) for k, v in tools_used_dict.items()}

        cross_run_metadata_item = CrossRunMetadata(
            run_name=archive_dir.name,
            avg_duration_in_minutes=avg_duration_in_minutes,
            avg_tokens=avg_tokens,
            tools_used=tools_used,
            tools_used_dict=tools_used_dict,
            tool_proportions=tool_proportions,
            tool_proportions_log=tool_proportions_log,
            sum_log_proportions=sum_log_proportions,
            original_proportions=original_proportions,
            timeout_rate=timeout_rate,
            pass_rate=pass_rate,
        )
        cross_run_metadata_item.pprint()
        cross_run_metadata[archive_dir.name] = cross_run_metadata_item

        # timing, token usage, tool usage, etc.
        # print(archive_dir)
        # print(report)


    return cross_run_metadata