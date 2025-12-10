load('ext://helm_resource', 'helm_resource', 'helm_repo')

k8s_yaml('./helm/local/config.yml')
k8s_yaml('./helm/local/clickhouse.yml')
k8s_resource(
    'clickhouse',
    labels=['database']
)

helm_repo(
    'nats',
    'https://nats-io.github.io/k8s/helm/charts/',
    resource_name='nats-repo',
    labels=['remote-charts']
)

helm_resource(
    'nats',
    'nats/nats',
    resource_deps=['nats-repo'],
    flags=['--values=./helm/local/nats.yml'],
    labels=['siphon-nats']
)

local_resource(
    'siphon-chart',
    cmd='git clone https://gitlab.com/gitlab-org/analytics-section/platform-insights/siphon-helm-charts.git .charts/siphon 2>/dev/null || git -C .charts/siphon pull',
    labels=['remote-charts']
)

local_resource(
    'prometheus-crds',
    cmd='kubectl apply --server-side -f https://raw.githubusercontent.com/prometheus-operator/prometheus-operator/main/example/prometheus-operator-crd/monitoring.coreos.com_podmonitors.yaml',
    labels=['remote-charts']
)

helm_resource(
    'siphon',
    '.charts/siphon/chart',
    namespace='siphon',
    resource_deps=['siphon-chart', 'prometheus-crds'],
    flags=['--create-namespace', '--values=./helm/local/siphon.yml'],
    labels=['siphon-nats']
)

docker_build(
    'knowledge-graph-indexer',
    '.',
    dockerfile='Dockerfile.indexer'
)

docker_build(
    'knowledge-graph-migrate',
    '.',
    dockerfile='Dockerfile.migrate'
)

k8s_yaml('./helm/local/migrate.yml')
k8s_resource(
    'migrate',
    resource_deps=['clickhouse'],
    labels=['database'],
    trigger_mode=TRIGGER_MODE_MANUAL,
    auto_init=True
)

k8s_yaml('./helm/local/indexer.yml')
k8s_resource(
    'indexer',
    resource_deps=['nats', 'clickhouse', 'migrate'],
    labels=['knowledge-graph']
)
