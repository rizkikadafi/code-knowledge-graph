load('ext://helm_resource', 'helm_resource', 'helm_repo')

helm_repo(
    'bitnami',
    'https://charts.bitnami.com/bitnami',
    resource_name='bitnami-repo',
    labels=['remote-charts']
)

helm_resource(
    'clickhouse',
    'bitnami/clickhouse',
    resource_deps=['bitnami-repo'],
    flags=['--values=./helm/local/clickhouse.yml'],
    labels=['knowledge-graph']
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
    cmd='git clone https://gitlab.com/gitlab-org/analytics-section/platform-insights/siphon-helm-charts.git .charts/siphon 2>/dev/null || git pull',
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

k8s_yaml('./helm/local/indexer.yml')
k8s_resource(
    'indexer',
    resource_deps=['nats'],
    labels=['knowledge-graph']
)
