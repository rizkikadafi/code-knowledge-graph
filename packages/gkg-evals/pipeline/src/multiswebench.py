from dataclasses import dataclass, field
from typing import List
import subprocess
import json
import sys

from constants import MULTISWEBENCH_CONFIG_PATH, MULTISWEBENCH_OUTPUT_DIR, MULTISWEBENCH_LOCATION, BASE_DIR, MULTISWEBENCH_WORKDIR

FIX_PATCH_RUN_CMD = "bash -c \"apt update && apt install -y patch && sed -i 's@git apply /home/test.patch /home/fix.patch@patch --batch --fuzz=5 -p1 -i /home/test.patch;patch --batch --fuzz=5 -p1 -i /home/fix.patch@g' /home/fix-run.sh && bash /home/fix-run.sh\""

@dataclass
class MultiSweBenchConfig:
    mode: str = "evaluation"
    workdir: str = MULTISWEBENCH_WORKDIR.absolute().__str__()
    patch_files: List[str] = field(default_factory=list)
    dataset_files: List[str] = field(default_factory=list)
    force_build: bool = True
    output_dir: str = MULTISWEBENCH_OUTPUT_DIR.absolute().__str__()
    specifics: List[str] = field(default_factory=list)
    skips: List[str] = field(default_factory=list)
    repo_dir: str = BASE_DIR.absolute().__str__()
    need_clone: bool = False
    global_env: List[str] = field(default_factory=list)
    clear_env: bool = True
    stop_on_error: bool = True
    max_workers: int = 8
    max_workers_build_image: int = 8
    max_workers_run_instance: int = 8
    log_dir: str = "./data/logs"
    log_level: str = "DEBUG"
    fix_patch_run_cmd: str = FIX_PATCH_RUN_CMD

    def add_patch_file(self, patch_file: str):
        self.patch_files.append(patch_file)
    
    def add_dataset_file(self, dataset_file: str):
        self.dataset_files.append(dataset_file)

    def pprint(self):
        print(json.dumps(self.to_dict(), indent=4))

    def to_dict(self):
        return {
            "mode": self.mode,
            "workdir": self.workdir,
            "patch_files": self.patch_files,
            "dataset_files": self.dataset_files,
            "force_build": self.force_build,
            "output_dir": self.output_dir,
            "specifics": self.specifics,
            "skips": self.skips,
            "repo_dir": self.repo_dir,
            "need_clone": self.need_clone,
            "global_env": self.global_env,
            "clear_env": self.clear_env,
            "stop_on_error": self.stop_on_error,
            "max_workers": self.max_workers,
            "max_workers_build_image": self.max_workers_build_image,
            "max_workers_run_instance": self.max_workers_run_instance,
            "log_dir": self.log_dir,
            "log_level": self.log_level,
            "fix_patch_run_cmd": self.fix_patch_run_cmd
        }

    @classmethod
    def from_dict(cls, d: dict):
        return cls(
            mode=d.get("mode"),
            workdir=d.get("workdir"),
            patch_files=d.get("patch_files", []),
            dataset_files=d.get("dataset_files", []),
            force_build=d.get("force_build", False),
            output_dir=d.get("output_dir"),
            specifics=d.get("specifics", []),
            skips=d.get("skips", []),
            repo_dir=d.get("repo_dir", "./data/repos"),
            need_clone=d.get("need_clone", False),
            global_env=d.get("global_env", []),
            clear_env=d.get("clear_env", True),
            stop_on_error=d.get("stop_on_error", True),
            max_workers=d.get("max_workers", 8),
            max_workers_build_image=d.get("max_workers_build_image", 8),
            max_workers_run_instance=d.get("max_workers_run_instance", 8),
            log_dir=d.get("log_dir", "./data/logs"),
            log_level=d.get("log_level", "DEBUG"),
            fix_patch_run_cmd=d.get("fix_patch_run_cmd", FIX_PATCH_RUN_CMD)
        )

@dataclass
class MultiSweBenchPatch:
    org: str
    repo: str
    number: int
    fix_patch: str

    def to_dict(self):
        return {"org": self.org, "repo": self.repo, "number": self.number, "fix_patch": self.fix_patch}

    @classmethod
    def from_dict(cls, d: dict):
        return cls(
            org=d.get("org"),
            repo=d.get("repo"),
            number=d.get("number"),
            fix_patch=d.get("fix_patch")
        )

def run_multiswebench(config: MultiSweBenchConfig):
    cwd = MULTISWEBENCH_LOCATION.absolute().resolve().__str__()
    MULTISWEBENCH_WORKDIR.mkdir(parents=True, exist_ok=True)
    with open(MULTISWEBENCH_CONFIG_PATH, "w") as f:
        json.dump(config.to_dict(), f)
    print(f"Running multiswebench with config: {config.pprint()}")
    # subprocess.run([sys.executable, "-m", "multi_swe_bench.harness.run_evaluation", "--config", MULTISWEBENCH_CONFIG_PATH], cwd=cwd)
