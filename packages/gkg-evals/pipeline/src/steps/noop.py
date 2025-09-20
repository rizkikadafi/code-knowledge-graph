from src.utils import TomlConfig
from src.cross_run_analysis.analysis import analyze_cross_run
from src.cross_run_analysis.plotting import plot_cross_run_results

# Use this as a place to test in-progress work or new features
def noop(toml_config: TomlConfig):
    metadata = analyze_cross_run()
    # plot_cross_run_results(metadata)
    # passso 