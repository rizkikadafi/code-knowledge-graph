#!/usr/bin/env python3
"""Summarize tool usage and token counts from run_artifacts reports."""

from __future__ import annotations

import json
from dataclasses import dataclass, asdict
from pathlib import Path
from typing import Dict, List, Optional, Tuple

BASE_DIR = Path(__file__).resolve().parents[1] / "run_artifacts"
OUTPUT_PATH = Path(__file__).resolve().parents[1] / "run_artifacts_summary.json"


@dataclass
class TestSummary:
    timestamp: str
    run_name: str
    session_id: str
    instance_id: Optional[str]
    total_tool_calls: int
    tool_breakdown: Dict[str, int]
    tokens_total: int
    tokens_input: int
    tokens_output: int
    tokens_reasoning: int


@dataclass
class RunAggregate:
    timestamp: str
    run_name: str
    test_count: int
    total_tool_calls: int
    total_tokens: int
    resolved_instances: int
    total_instances: int
    pass_rate: float


@dataclass
class LabelAggregate:
    label: str
    total_tests: int
    total_tool_calls: int
    total_tokens: int
    runs_counted: int
    total_resolved: int
    total_instances: int

    def to_dict(self) -> Dict:
        avg_tool_calls_per_test = (
            self.total_tool_calls / self.total_tests if self.total_tests else 0
        )
        avg_tokens_per_test = self.total_tokens / self.total_tests if self.total_tests else 0
        avg_tool_calls_per_run = (
            self.total_tool_calls / self.runs_counted if self.runs_counted else 0
        )
        avg_tokens_per_run = (
            self.total_tokens / self.runs_counted if self.runs_counted else 0
        )
        pass_rate = (
            self.total_resolved / self.total_instances * 100
            if self.total_instances
            else 0
        )
        return {
            "label": self.label,
            "runs_counted": self.runs_counted,
            "total_tests": self.total_tests,
            "total_tool_calls": self.total_tool_calls,
            "total_tokens": self.total_tokens,
            "total_resolved_instances": self.total_resolved,
            "total_instances": self.total_instances,
            "avg_tool_calls_per_test": avg_tool_calls_per_test,
            "avg_tokens_per_test": avg_tokens_per_test,
            "avg_tool_calls_per_run": avg_tool_calls_per_run,
            "avg_tokens_per_run": avg_tokens_per_run,
            "avg_pass_rate": pass_rate,
        }


def load_fixture_map(session_data_path: Path) -> Dict[str, str]:
    fixture_map: Dict[str, str] = {}
    if not session_data_path.exists():
        return fixture_map
    with session_data_path.open("r", encoding="utf-8") as handle:
        for line in handle:
            line = line.strip()
            if not line:
                continue
            record = json.loads(line)
            session_id = record.get("session_id")
            fixture = record.get("fixture", {})
            instance_id = fixture.get("instance_id")
            if session_id and instance_id:
                fixture_map[session_id] = instance_id
    return fixture_map


def summarize() -> Dict[str, List[Dict]]:
    if not BASE_DIR.exists():
        raise SystemExit(f"run_artifacts directory not found at {BASE_DIR}")

    per_test: List[TestSummary] = []
    per_run: Dict[Tuple[str, str], RunAggregate] = {}
    label_totals: Dict[str, LabelAggregate] = {}

    for timestamp_dir in sorted(BASE_DIR.iterdir()):
        if not timestamp_dir.is_dir():
            continue
        for run_dir in sorted(timestamp_dir.iterdir()):
            if not run_dir.is_dir():
                continue
            report_path = run_dir / "swebench_report.json"
            if not report_path.exists():
                continue
            fixture_map = load_fixture_map(run_dir / "session_data.jsonl")
            with report_path.open("r", encoding="utf-8") as handle:
                report = json.load(handle)
            stats = report.get("stats", [])
            swebench_report = report.get("swe_bench_internal_report", {})
            resolved_instances = swebench_report.get("resolved_instances", 0)
            total_instances = swebench_report.get("total_instances", 0)

            key = (timestamp_dir.name, run_dir.name)
            aggregate = per_run.get(key)
            if aggregate is None:
                aggregate = RunAggregate(
                    timestamp=timestamp_dir.name,
                    run_name=run_dir.name,
                    test_count=0,
                    total_tool_calls=0,
                    total_tokens=0,
                    resolved_instances=0,
                    total_instances=0,
                    pass_rate=0.0,
                )
                per_run[key] = aggregate

            for stat in stats:
                session_id = stat.get("session_id", "")
                counts = stat.get("counts", {})
                tools_used = counts.get("tools_used", {})
                total_tool_calls = sum(tools_used.values())
                tokens = stat.get("tokens", {})
                summary = TestSummary(
                    timestamp=timestamp_dir.name,
                    run_name=run_dir.name,
                    session_id=session_id,
                    instance_id=fixture_map.get(session_id),
                    total_tool_calls=total_tool_calls,
                    tool_breakdown=tools_used,
                    tokens_total=tokens.get("total", 0),
                    tokens_input=tokens.get("input", 0),
                    tokens_output=tokens.get("output", 0),
                    tokens_reasoning=tokens.get("reasoning", 0),
                )
                per_test.append(summary)
                aggregate.test_count += 1
                aggregate.total_tool_calls += total_tool_calls
                aggregate.total_tokens += summary.tokens_total

            aggregate.resolved_instances = resolved_instances
            aggregate.total_instances = total_instances
            aggregate.pass_rate = (
                resolved_instances / total_instances * 100
                if total_instances
                else 0.0
            )

            label = run_dir.name
            label_agg = label_totals.get(label)
            if label_agg is None:
                label_agg = LabelAggregate(
                    label=label,
                    total_tests=0,
                    total_tool_calls=0,
                    total_tokens=0,
                    runs_counted=0,
                    total_resolved=0,
                    total_instances=0,
                )
                label_totals[label] = label_agg
            label_agg.total_tests += aggregate.test_count
            label_agg.total_tool_calls += aggregate.total_tool_calls
            label_agg.total_tokens += aggregate.total_tokens
            label_agg.runs_counted += 1
            label_agg.total_resolved += resolved_instances
            label_agg.total_instances += total_instances

    per_run_sorted = sorted(per_run.values(), key=lambda x: (x.timestamp, x.run_name))

    overall_tests = sum(item.test_count for item in per_run_sorted)
    overall_tools = sum(item.total_tool_calls for item in per_run_sorted)
    overall_tokens = sum(item.total_tokens for item in per_run_sorted)
    overall_resolved = sum(item.resolved_instances for item in per_run_sorted)
    overall_instances = sum(item.total_instances for item in per_run_sorted)
    overall_summary = {
        "test_count": overall_tests,
        "total_tool_calls": overall_tools,
        "total_tokens": overall_tokens,
        "total_resolved_instances": overall_resolved,
        "total_instances": overall_instances,
        "avg_tool_calls_per_test": (
            overall_tools / overall_tests if overall_tests else 0
        ),
        "avg_tokens_per_test": (
            overall_tokens / overall_tests if overall_tests else 0
        ),
        "avg_pass_rate": (
            overall_resolved / overall_instances * 100
            if overall_instances
            else 0
        ),
    }

    return {
        "per_test": [asdict(item) for item in per_test],
        "per_run_totals": [asdict(item) for item in per_run_sorted],
        "per_label_totals": [label_totals[label].to_dict() for label in sorted(label_totals)],
        "overall_totals": overall_summary,
    }


def main() -> None:
    summary = summarize()
    with OUTPUT_PATH.open("w", encoding="utf-8") as handle:
        json.dump(summary, handle, indent=2)

    print(f"Wrote summary to {OUTPUT_PATH}")
    print("Per-run totals:")
    for aggregate in summary["per_run_totals"]:
        timestamp = aggregate["timestamp"]
        run_name = aggregate["run_name"]
        tests = aggregate["test_count"]
        total_tools = aggregate["total_tool_calls"]
        total_tokens = aggregate["total_tokens"]
        pass_rate = aggregate.get("pass_rate", 0.0)
        print(
            f"  {timestamp} / {run_name}: tests={tests}, tools={total_tools}, tokens={total_tokens}, pass_rate={pass_rate:.2f}%"
        )

    if summary.get("per_label_totals"):
        print("\nPer-label averages:")
        for label_summary in summary["per_label_totals"]:
            print(
                "  {label}: runs={runs_counted}, avg tools/test={avg_tool_calls_per_test:.2f}, "
                "avg tokens/test={avg_tokens_per_test:.2f}, avg pass rate={avg_pass_rate:.2f}%"
                .format(**label_summary)
            )

    if summary.get("overall_totals"):
        overall = summary["overall_totals"]
        print(
            "\nOverall across all runs: avg tools/test={avg_tool_calls_per_test:.2f}, "
            "avg tokens/test={avg_tokens_per_test:.2f}, avg pass rate={avg_pass_rate:.2f}%"
            .format(**overall)
        )


if __name__ == "__main__":
    main()
