from src.utils import TomlConfig
from src.cross_run_analysis.analysis import test_plot

# Use this as a place to test in-progress work or new features
def noop(toml_config: TomlConfig):
    test_plot()
    pass