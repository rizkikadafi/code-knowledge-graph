for i in {1..5}; do
    echo "Starting iteration $i of 5"
    
    rm -rf /Users/angelo/developer/knowledge-graph/packages/gkg-evals/data

    mise run gkg-evals /Users/angelo/developer/knowledge-graph/packages/gkg-evals/runs_config/baseline.toml download  --local 
    mise run gkg-evals /Users/angelo/developer/knowledge-graph/packages/gkg-evals/runs_config/baseline.toml index --local 
    mise run gkg-evals /Users/angelo/developer/knowledge-graph/packages/gkg-evals/runs_config/baseline.toml agent  --local 
    mise run gkg-evals /Users/angelo/developer/knowledge-graph/packages/gkg-evals/runs_config/baseline.toml agent  --local 
    mise run gkg-evals /Users/angelo/developer/knowledge-graph/packages/gkg-evals/runs_config/baseline.toml evals  --local 
    mise run gkg-evals /Users/angelo/developer/knowledge-graph/packages/gkg-evals/runs_config/baseline.toml report  --local

    mise run gkg-evals /Users/angelo/developer/knowledge-graph/packages/gkg-evals/runs_config/gkg-only.toml download  --local 
    mise run gkg-evals /Users/angelo/developer/knowledge-graph/packages/gkg-evals/runs_config/gkg-only.toml index --local 
    mise run gkg-evals /Users/angelo/developer/knowledge-graph/packages/gkg-evals/runs_config/gkg-only.toml agent  --local 
    mise run gkg-evals /Users/angelo/developer/knowledge-graph/packages/gkg-evals/runs_config/gkg-only.toml agent  --local 
    mise run gkg-evals /Users/angelo/developer/knowledge-graph/packages/gkg-evals/runs_config/gkg-only.toml evals  --local 
    mise run gkg-evals /Users/angelo/developer/knowledge-graph/packages/gkg-evals/runs_config/gkg-only.toml report  --local

    mise run gkg-evals /Users/angelo/developer/knowledge-graph/packages/gkg-evals/runs_config/base-and-gkg.toml download  --local 
    mise run gkg-evals /Users/angelo/developer/knowledge-graph/packages/gkg-evals/runs_config/base-and-gkg.toml index --local 
    mise run gkg-evals /Users/angelo/developer/knowledge-graph/packages/gkg-evals/runs_config/base-and-gkg.toml agent  --local 
    mise run gkg-evals /Users/angelo/developer/knowledge-graph/packages/gkg-evals/runs_config/base-and-gkg.toml agent  --local 
    mise run gkg-evals /Users/angelo/developer/knowledge-graph/packages/gkg-evals/runs_config/base-and-gkg.toml evals  --local 
    mise run gkg-evals /Users/angelo/developer/knowledge-graph/packages/gkg-evals/runs_config/base-and-gkg.toml report  --local 

    mise run gkg-evals /Users/angelo/developer/knowledge-graph/packages/gkg-evals/runs_config/gkg-only.toml archive  --local
    
    echo "Completed iteration $i of 5"
done