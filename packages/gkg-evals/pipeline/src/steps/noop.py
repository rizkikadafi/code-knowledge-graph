from src.utils import TomlConfig
from src.cross_run_analysis.analysis import analyze_cross_run

# Use this as a place to test in-progress work or new features
def noop(toml_config: TomlConfig):
    analyze_cross_run()
    pass