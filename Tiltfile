load('ext://helm_resource', 'helm_resource', 'helm_repo')

is_ci = os.environ.get('CI', '') != ''

if is_ci:
    k8s_yaml('./helm/local/postgres.yml')
    k8s_resource(
        'postgres',
        labels=['database']
    )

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

# Check the version of the siphon chart and download it from the GitLab repository if it's not already present
local_resource(
    'siphon-chart',
    cmd='''
SIPHON_CHART_VERSION="1.0.1"
if [ ! -f .charts/siphon/.version ] || [ "$(cat .charts/siphon/.version)" != "$SIPHON_CHART_VERSION" ]; then
    rm -rf .charts/siphon
    mkdir -p .charts/siphon
    curl -fsSL "https://gitlab.com/gitlab-org/analytics-section/platform-insights/siphon-helm-charts/-/archive/v${SIPHON_CHART_VERSION}/siphon-helm-charts-v${SIPHON_CHART_VERSION}.tar.gz" | tar -xzf - -C .charts/siphon --strip-components=1
    echo "$SIPHON_CHART_VERSION" > .charts/siphon/.version
fi
''',
    labels=['remote-charts']
)

local_resource(
    'prometheus-crds',
    cmd='kubectl apply --server-side -f https://raw.githubusercontent.com/prometheus-operator/prometheus-operator/main/example/prometheus-operator-crd/monitoring.coreos.com_podmonitors.yaml',
    labels=['remote-charts']
)

siphon_values = './helm/local/siphon-ci.yml' if is_ci else './helm/local/siphon.yml'
siphon_deps = ['siphon-chart', 'prometheus-crds', 'postgres'] if is_ci else ['siphon-chart', 'prometheus-crds']

helm_resource(
    'siphon',
    '.charts/siphon/chart',
    namespace='siphon',
    resource_deps=siphon_deps,
    flags=['--create-namespace', '--values=' + siphon_values],
    labels=['siphon-nats']
)

docker_build(
    'knowledge-graph',
    '.',
    dockerfile='Dockerfile'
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

k8s_yaml('./helm/local/webserver.yml')
k8s_resource(
    'webserver',
    resource_deps=['nats', 'clickhouse'],
    labels=['knowledge-graph']
)
