import json
import math
from pathlib import Path
from dataclasses import dataclass
from collections import defaultdict

from src.opencode.opencode import OpencodeRunSessionData

from src.constants import ARCHIVE_DIR, SWEBENCH_REPORT_PATH, SESSION_DATA_PATH


@dataclass
class CrossRunMetadata:
    run_name: str 
    avg_duration_in_minutes: float
    resolved_instances_counts: dict[str, int]
    total_tools_used: int
    avg_tokens: float
    avg_tools_used: int
    tool_proportions: dict
    pass_rate: float
    timeout_rate: float
    tool_proportions_log: dict
    sum_log_proportions: float
    original_proportions: dict
    tools_used_dict: dict
    is_agg: bool = False

    def pprint(self):
        print("--------------------------------")
        print(f"{self.run_name} pass rate: {self.pass_rate}%")
        print(f"{self.run_name} timeout rate: {self.timeout_rate}%")
        print(f"{self.run_name} avg duration: {self.avg_duration_in_minutes} minutes")
        print(f"{self.run_name} avg tokens: {self.avg_tokens} kTokens")
        print(f"{self.run_name} total tools used: {self.total_tools_used}")
        print(f"{self.run_name} resolved instances counts: {json.dumps(self.resolved_instances_counts, indent=4)}")
        print(f"{self.run_name}: {self.avg_tools_used} avg tools used")
        print("Tool uses proportions (log10 scale for better visibility):")
        print(f"{self.run_name}: {json.dumps(self.tool_proportions, indent=4)}")
        print(f"{self.run_name}: {sum(self.tool_proportions.values())} sum log proportions")
        print("Tool uses proportions (original %):")
        print(f"{self.run_name}: {json.dumps(self.original_proportions, indent=4)}")
        print(f"tools used dict: {json.dumps(self.tools_used_dict, indent=4)}")
        print("--------------------------------")

    @classmethod
    def avg(cls, cross_run_metadata: list['CrossRunMetadata']) -> 'CrossRunMetadata':
        head = cross_run_metadata[0]

        # Collect all unique keys from all instances to handle missing keys
        all_tool_proportion_keys = set()
        all_tool_proportion_log_keys = set()
        all_original_proportion_keys = set()
        all_tools_used_dict_keys = set()
        all_resolved_instances_counts_keys = set()
        
        for item in cross_run_metadata:
            all_tool_proportion_keys.update(item.tool_proportions.keys())
            all_tool_proportion_log_keys.update(item.tool_proportions_log.keys())
            all_original_proportion_keys.update(item.original_proportions.keys())
            all_tools_used_dict_keys.update(item.tools_used_dict.keys())
            all_resolved_instances_counts_keys.update(item.resolved_instances_counts.keys())

        # Sum the resolved instances counts
        resolved_instances_counts = {k: sum(item.resolved_instances_counts.get(k, 0) for item in cross_run_metadata) for k in all_resolved_instances_counts_keys}

        return cls(
            run_name=head.run_name,
            avg_duration_in_minutes=sum(item.avg_duration_in_minutes for item in cross_run_metadata) / len(cross_run_metadata),
            resolved_instances_counts=resolved_instances_counts,
            total_tools_used=sum(item.total_tools_used for item in cross_run_metadata),
            avg_tokens=sum(item.avg_tokens for item in cross_run_metadata) / len(cross_run_metadata),
            avg_tools_used=sum(item.avg_tools_used for item in cross_run_metadata) / len(cross_run_metadata),
            tool_proportions={k: sum(item.tool_proportions.get(k, 0) for item in cross_run_metadata) / len(cross_run_metadata) for k in all_tool_proportion_keys},
            tool_proportions_log={k: sum(item.tool_proportions_log.get(k, 0) for item in cross_run_metadata) / len(cross_run_metadata) for k in all_tool_proportion_log_keys},
            sum_log_proportions=sum(item.sum_log_proportions for item in cross_run_metadata),
            original_proportions={k: sum(item.original_proportions.get(k, 0) for item in cross_run_metadata) / len(cross_run_metadata) for k in all_original_proportion_keys},
            tools_used_dict={k: sum(item.tools_used_dict.get(k, 0) for item in cross_run_metadata) / len(cross_run_metadata) for k in all_tools_used_dict_keys},
            timeout_rate=sum(item.timeout_rate for item in cross_run_metadata) / len(cross_run_metadata),
            pass_rate=sum(item.pass_rate for item in cross_run_metadata) / len(cross_run_metadata),
            is_agg=True,
        )

    def venn(self):
        pass
        

def parse_session_data(session_data: list[OpencodeRunSessionData]):
    pass

def analyze_cross_run(pinned_run: str = None) -> dict[str, CrossRunMetadata]:
    archive_dirs = []
    for archive_dir in ARCHIVE_DIR.glob("*"):
        if pinned_run and archive_dir.name != pinned_run:
            continue
        archive_dirs.append(archive_dir.glob("*"))

    archive_paths : list[Path] = []
    for archive_path in archive_dirs:
        for archive_dir in archive_path:
            archive_paths.append(archive_dir)

    for p in archive_paths:
        print(p)
        
    cross_run_metadata = defaultdict(list)
    for path in archive_paths:
        report_path = path / SWEBENCH_REPORT_PATH
        with open(report_path, "r") as f:
            report = json.load(f)
        session_data_path = path / SESSION_DATA_PATH
        with open(session_data_path, "r") as f:
            session_data = [json.loads(line) for line in f.readlines()]
            session_data = [OpencodeRunSessionData.from_dict(session) for session in session_data]
        _parsed_session_data = parse_session_data(session_data)
        timeout_rate = sum(1 for session in session_data if session.killed and session.killed_reason == "timeout") / len(session_data) * 100
        timeout_rate = round(timeout_rate, 1)

        # NOTE: Use this for totals!
        session_stats_from_report = report["stats"]
        total_tools_used = 0
        for session_stat in session_stats_from_report:
            tool_counts = session_stat["counts"]["tools_used"]
            total_tools_used += sum(tool_counts.values())
            """
            {'session_id': 'ses_6af67a546ffeYG06BIKlzOF00P', 'counts': {'total_items': 126, 'assistant_messages': 1, 'user_messages': 1, 'message_parts': 124, 'parts_by_type': {'step-finish': 29, 'text': 24, 'tool': 28, 'step-start': 29, 'patch': 14}, 'tools_used': {'read': 11, 'grep': 8, 'todowrite': 4, 'knowledge-graph_search_codebase_definitions': 1, 'knowledge-graph_list_projects': 1, 'edit': 2, 'knowledge-graph_read_definitions': 1}}, 'cost': {'total': 0.7793874000000002, 'per_message': 0.7793874000000002}, 'tokens': {'input': 20, 'output': 6585, 'reasoning': 0, 'cache_read': 660029, 'cache_write': 29068, 'total': 6605}, 'timing': {'assistant_messages_with_timing': [{'id': 'msg_950985b2200126Qv4TRNXB8uJi', 'created': 1757993786146, 'completed': 1757993966196, 'duration_ms': 180050}], 'total_duration_ms': 180050}, 'is_agg': False}
            """
            # print("TEST_-----------------")
        
        swe_bench_internal_report = report["swe_bench_internal_report"]
        resolved_instances = swe_bench_internal_report["resolved_instances"]
        resolved_ids = swe_bench_internal_report["resolved_ids"]
        resolved_instances_counts = {k: 1 for k in resolved_ids}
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
            run_name=path.name,
            avg_duration_in_minutes=avg_duration_in_minutes,
            resolved_instances_counts=resolved_instances_counts,
            avg_tokens=avg_tokens,
            total_tools_used=total_tools_used,
            avg_tools_used=tools_used,
            tools_used_dict=tools_used_dict,
            tool_proportions=tool_proportions,
            tool_proportions_log=tool_proportions_log,
            sum_log_proportions=sum_log_proportions,
            original_proportions=original_proportions,
            timeout_rate=timeout_rate,
            pass_rate=pass_rate,
        )
        # cross_run_metadata_item.pprint()
        cross_run_metadata[path.name].append(cross_run_metadata_item)

        # timing, token usage, tool usage, etc.
        # print(archive_dir)
        # print(report)

    if not pinned_run:
        for k, v in cross_run_metadata.items():
            print(f"{k}: {len(v)}")
            avg_run = CrossRunMetadata.avg(v)
            avg_run.pprint()
            cross_run_metadata[k] = [avg_run]

    return {k: v[0] for k, v in cross_run_metadata.items()}

