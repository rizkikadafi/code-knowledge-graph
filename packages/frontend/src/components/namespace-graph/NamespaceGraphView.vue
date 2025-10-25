<script setup lang="ts">
import { ref, onMounted, onUnmounted, computed, watch, nextTick } from 'vue';
import { useQuery } from '@tanstack/vue-query';
import { Graph } from '@antv/g6';
import { Network, ZoomIn, ZoomOut, Maximize2, Search, Info, Database } from 'lucide-vue-next';
import NamespaceGraphSidebar from './NamespaceGraphSidebar.vue';
import NamespaceGraphSearch from './NamespaceGraphSearch.vue';
import NamespaceGraphSchemaViewer from './NamespaceGraphSchemaViewer.vue';
import { getNodeIconUrl } from './icons';
import { apiClient } from '@/api/client';
import { Button } from '@/components/ui/button';
import { Card } from '@/components/ui/card';
import { g6Utils } from '@/utils/g6Utils';

const graphContainer = ref<HTMLDivElement | null>(null);
let g6Graph: Graph | null = null;

const isSidePanelOpen = ref(false);
const isSearchVisible = ref(false);
const isSchemaViewerVisible = ref(false);
const selectedNode = ref<any>(null);
const selectedProperties = ref<{ name: string; value: any; isPrimaryKey: boolean }[]>([]);
const expandedNodes = ref<Set<string>>(new Set());
const expansionData = ref<Map<string, { nodes: any[]; rels: any[] }>>(new Map());

// Click delay to distinguish between single-click and double-click
let clickTimeout: number | null = null;

const { data: graphData, isLoading } = useQuery({
  queryKey: ['namespace-graph-initial'],
  queryFn: () => apiClient.fetchNamespaceGraphInitial(),
});

const { data: schemaData } = useQuery({
  queryKey: ['namespace-graph-schema'],
  queryFn: () => apiClient.fetchNamespaceGraphSchema(),
});

const nodeColors: Record<string, string> = {
  gl_group: '#8B5CF6',
  gl_project: '#3B82F6',
  gl_user: '#10B981',
  gl_issue: '#EF4444',
  gl_mr: '#F59E0B',
  gl_epic: '#EC4899',
  gl_branch: '#06B6D4',
  gl_ci_pipeline: '#6366F1',
  gl_ci_stage: '#7C3AED',
  gl_ci_job: '#8B5CF6',
  gl_ci_runner: '#5B21B6',
  gl_ci_runner_machine: '#6D28D9',
  gl_ci_pipeline_variable: '#A78BFA',
  gl_vulnerability: '#DC2626',
  gl_vulnerability_finding: '#EF4444',
  gl_vulnerability_scanner: '#F87171',
  gl_vulnerability_identifier: '#FCA5A5',
  gl_vulnerability_feedback: '#FEE2E2',
  gl_issue_note: '#FDE68A',
  gl_mr_note: '#FCD34D',
  gl_issue_description: '#FEF3C7',
  gl_mr_description: '#FEF9C3',
  gl_epic_description: '#FEFCE8',
};

const getNodeColor = (label: string): string => {
  return nodeColors[label] || '#64748B';
};

const getPrimaryKeyForLabel = (label: string): string => {
  const primaryKeys: Record<string, string> = {
    gl_group: 'group_id',
    gl_project: 'id',
    gl_user: 'id',
    gl_issue: 'id',
    gl_mr: 'id',
    gl_epic: 'id',
    gl_branch: 'id',
  };
  return primaryKeys[label] || 'id';
};

const getNodeLabelField = (nodeType: string): string => {
  const labelFields: Record<string, string> = {
    gl_group: 'full_path',
    gl_project: 'full_path',
    gl_user: 'username',
    gl_issue: 'title',
    gl_mr: 'title',
    gl_epic: 'title',
    gl_branch: 'name',
    gl_ci_pipeline: 'id',
    gl_ci_stage: 'name',
    gl_ci_job: 'name',
    gl_ci_runner: 'name',
    gl_ci_runner_machine: 'system_xid',
    gl_ci_pipeline_variable: 'key',
    gl_vulnerability: 'title',
    gl_vulnerability_finding: 'name',
    gl_vulnerability_scanner: 'name',
    gl_vulnerability_identifier: 'name',
    gl_issue_note: 'note',
    gl_mr_note: 'note',
    gl_issue_description: 'description',
    gl_mr_description: 'description',
    gl_epic_description: 'description',
    gl_vulnerability_feedback: 'comment',
  };
  return labelFields[nodeType] || 'id';
};

const truncateLabel = (text: string, maxLength: number = 40): string => {
  if (text.length <= maxLength) return text;
  return `${text.substring(0, maxLength - 3)}...`;
};

// Node size based on type (similar to gitlab-wrapped)
const getNodeSize = (nodeType: string): number => {
  const sizes: Record<string, number> = {
    gl_group: 45, // Larger for groups (like epics)
    gl_project: 40, // Projects
    gl_epic: 40,
    gl_issue: 32, // Medium for issues
    gl_mr: 28, // Smaller for MRs
    gl_user: 32,
    gl_branch: 28,
    gl_ci_pipeline: 30,
    gl_ci_stage: 26,
    gl_ci_job: 24,
    gl_ci_runner: 28,
    gl_vulnerability: 34,
  };
  return sizes[nodeType] || 30;
};

// Get icon URL for node type
const getNodeIcon = (nodeType: string): string => {
  return getNodeIconUrl(nodeType);
};

const extractGraphData = (data: any) => {
  const nodesMap: Record<string, any> = {};
  const edgesMap: Record<string, any> = {};

  /* eslint-disable no-underscore-dangle */
  data.rows?.forEach((row: any) => {
    ['a', 'b'].forEach((key) => {
      const node = row[key];
      if (node && node._label && node._id) {
        const nodeId = `${node._id.table}_${node._id.offset}`;
        if (!nodesMap[nodeId]) {
          const color = getNodeColor(node._label);
          const labelField = getNodeLabelField(node._label);
          const label = truncateLabel(String(node[labelField] || nodeId));
          const nodeSize = getNodeSize(node._label);
          const icon = getNodeIcon(node._label);

          nodesMap[nodeId] = {
            id: nodeId,
            data: {
              properties: node,
              label: node._label,
              nodeType: node._label,
              iconUrl: icon,
            },
            style: {
              size: nodeSize,
              fill: color,
              stroke: g6Utils.shadeColor(color, -20),
              lineWidth: 2,
              labelText: label,
              labelFill: '#ffffff',
              labelFontSize: 10,
              labelBackground: true,
              labelBackgroundFill: 'rgba(0, 0, 0, 0.7)',
              labelBackgroundRadius: 4,
              labelMaxWidth: 150,
              iconSrc: icon,
              iconWidth: nodeSize * 0.6,
              iconHeight: nodeSize * 0.6,
              labelOffsetY: 6,
              badges: [
                {
                  text: node._label,
                  position: 'bottom',
                  type: 'text',
                  fill: '#ffffff',
                  background: {
                    fill: g6Utils.shadeColor(color, -40),
                    padding: [2, 4],
                    radius: 4,
                  },
                  fontSize: 9,
                  offsetY: -nodeSize / 2 + 3,
                },
              ],
            },
          };
        }
      }
    });

    const rel = row.r;
    if (rel && rel._label && rel._src && rel._dst) {
      const srcId = `${rel._src.table}_${rel._src.offset}`;
      const dstId = `${rel._dst.table}_${rel._dst.offset}`;
      const edgeId = `${srcId}-${rel._label}-${dstId}`;

      if (!edgesMap[edgeId]) {
        edgesMap[edgeId] = {
          id: edgeId,
          source: srcId,
          target: dstId,
          data: {
            label: rel._label,
            properties: rel,
          },
          style: {
            labelText: rel._label,
            labelFontSize: 8,
            labelBackground: true,
            labelBackgroundFill: '#fff',
            labelBackgroundOpacity: 0.8,
          },
        };
      }
    }
  });
  /* eslint-enable no-underscore-dangle */

  return {
    nodes: Object.values(nodesMap),
    edges: Object.values(edgesMap),
  };
};

const addNeighborsToGraph = (nodes: any[], rels: any[]) => {
  if (!g6Graph) return;

  const currentData = g6Graph.getData();
  const existingNodeIds = new Set(currentData.nodes?.map((n: any) => n.id) || []);
  const existingEdgeIds = new Set(currentData.edges?.map((e: any) => e.id) || []);

  const { nodes: newNodes, edges: newEdges } = extractGraphData({
    rows: rels.map((rel) => ({ r: rel })),
  });

  /* eslint-disable no-underscore-dangle */
  nodes.forEach((node) => {
    if (!node._id || !node._label) return;
    const nodeId = `${node._id.table}_${node._id.offset}`;

    if (existingNodeIds.has(nodeId)) return;

    const color = getNodeColor(node._label);
    const labelField = getNodeLabelField(node._label);
    const label = truncateLabel(String(node[labelField] || nodeId));
    const nodeSize = getNodeSize(node._label);
    const icon = getNodeIcon(node._label);

    newNodes.push({
      id: nodeId,
      data: {
        properties: node,
        label: node._label,
        nodeType: node._label,
        iconUrl: icon,
      },
      style: {
        size: nodeSize,
        fill: color,
        stroke: g6Utils.shadeColor(color, -20),
        lineWidth: 2,
        labelText: label,
        labelFill: '#ffffff',
        labelFontSize: 10,
        labelBackground: true,
        labelBackgroundFill: 'rgba(0, 0, 0, 0.7)',
        labelBackgroundRadius: 4,
        labelMaxWidth: 150,
        iconSrc: icon,
        iconWidth: nodeSize * 0.6,
        iconHeight: nodeSize * 0.6,
        labelOffsetY: 6,
        badges: [
          {
            text: node._label,
            position: 'bottom',
            type: 'text',
            fill: '#ffffff',
            background: {
              fill: g6Utils.shadeColor(color, -40),
              padding: [2, 4],
              radius: 4,
            },
            fontSize: 9,
            offsetY: -nodeSize / 2 + 3,
          },
        ],
      },
    });
  });
  /* eslint-enable no-underscore-dangle */

  const filteredNewNodes = newNodes.filter((n: any) => !existingNodeIds.has(n.id));
  const filteredNewEdges = newEdges.filter((e: any) => !existingEdgeIds.has(e.id));

  g6Graph.addData({
    nodes: filteredNewNodes,
    edges: filteredNewEdges,
  });

  // Force layout recalculation after adding new nodes
  // Stop any existing layout animation
  g6Graph.stopLayout();

  // Re-run the layout to properly position new nodes
  g6Graph.layout();

  g6Graph.render();

  // Give the layout a moment to settle, then fit to view
  setTimeout(() => {
    g6Utils.fitToView(g6Graph as any);
  }, 300);
};

const redrawGraph = () => {
  if (!g6Graph || !graphData.value) return;

  const { nodes, edges } = extractGraphData(graphData.value);
  g6Graph.setData({ nodes, edges });
  g6Graph.render();

  expansionData.value.forEach((expansion, _nodeId) => {
    addNeighborsToGraph(expansion.nodes, expansion.rels);
  });
};

const collapseNode = (nodeId: string) => {
  const expansion = expansionData.value.get(nodeId);
  if (!expansion) return;

  expansionData.value.delete(nodeId);
  expandedNodes.value.delete(nodeId);

  /* eslint-disable no-underscore-dangle */
  expansion.nodes.forEach((neighbor: any) => {
    if (neighbor._id) {
      const neighborId = `${neighbor._id.table}_${neighbor._id.offset}`;
      collapseNode(neighborId);
    }
  });
  /* eslint-enable no-underscore-dangle */

  redrawGraph();
};

const handleNodeClick = (nodeData: any) => {
  // Clear any existing click timeout
  if (clickTimeout !== null) {
    clearTimeout(clickTimeout);
    clickTimeout = null;
  }

  // Delay opening sidebar to distinguish from double-click
  // If double-click happens within 300ms, this timeout will be cancelled
  clickTimeout = setTimeout(() => {
    selectedNode.value = nodeData;

    if (!isSidePanelOpen.value) {
      isSidePanelOpen.value = true;
    }

    /* eslint-disable no-underscore-dangle */
    const props = nodeData.data.properties;
    const label = props._label;
    /* eslint-enable no-underscore-dangle */

    const nodeTable = Array.isArray(schemaData.value?.node_tables)
      ? schemaData.value.node_tables.find((t: any) => t.name === label)
      : null;
    const primaryKeyProp =
      nodeTable && Array.isArray(nodeTable.properties)
        ? nodeTable.properties.find((p: any) => p.name === getPrimaryKeyForLabel(label))
        : null;

    selectedProperties.value = Object.entries(props)
      .filter(([key, value]) => !key.startsWith('_') && value !== null)
      .map(([name, value]) => ({
        name,
        value: String(value),
        isPrimaryKey: name === primaryKeyProp?.name,
      }));

    clickTimeout = null;
  }, 300) as unknown as number;
};

const handleNodeDoubleClick = async (nodeData: any) => {
  // Cancel the single-click timeout to prevent sidebar from opening
  if (clickTimeout !== null) {
    clearTimeout(clickTimeout);
    clickTimeout = null;
  }

  const nodeId = nodeData.id;

  if (expandedNodes.value.has(nodeId)) {
    collapseNode(nodeId);
    return;
  }

  /* eslint-disable no-underscore-dangle */
  const props = nodeData.data.properties;
  const label = props._label;
  const primaryKey = getPrimaryKeyForLabel(label);
  const primaryKeyValue = props[primaryKey];
  /* eslint-enable no-underscore-dangle */

  if (!primaryKeyValue) return;

  try {
    const neighborsData = await apiClient.fetchNamespaceGraphNeighbors(
      label,
      Number(primaryKeyValue),
      30,
    );

    expandedNodes.value.add(nodeId);
    expansionData.value.set(nodeId, {
      nodes: neighborsData.nodes,
      rels: neighborsData.relationships,
    });

    addNeighborsToGraph(neighborsData.nodes, neighborsData.relationships);
  } catch (_error) {
    // Silently fail
  }
};

const handleExpandNode = () => {
  if (selectedNode.value) {
    handleNodeDoubleClick(selectedNode.value);
  }
};

const handleCollapseNode = () => {
  if (selectedNode.value) {
    collapseNode(selectedNode.value.id);
  }
};

const isNodeExpanded = computed(() => {
  return selectedNode.value ? expandedNodes.value.has(selectedNode.value.id) : false;
});

const handleSearchNodeSelected = (node: any) => {
  /* eslint-disable no-underscore-dangle */
  if (!node._id || !node._label) return;

  const nodeId = `${node._id.table}_${node._id.offset}`;
  const color = getNodeColor(node._label);
  const labelField = getNodeLabelField(node._label);
  const label = truncateLabel(String(node[labelField] || nodeId));
  const nodeSize = getNodeSize(node._label);
  const icon = getNodeIcon(node._label);

  const nodeData = {
    id: nodeId,
    data: {
      properties: node,
      label: node._label,
      nodeType: node._label,
      iconUrl: icon,
    },
    style: {
      size: nodeSize,
      fill: color,
      stroke: g6Utils.shadeColor(color, -20),
      lineWidth: 2,
      labelText: label,
      labelFill: '#ffffff',
      labelFontSize: 10,
      labelBackground: true,
      labelBackgroundFill: 'rgba(0, 0, 0, 0.7)',
      labelBackgroundRadius: 4,
      labelMaxWidth: 150,
      iconSrc: icon,
      iconWidth: nodeSize * 0.6,
      iconHeight: nodeSize * 0.6,
      labelOffsetY: 6,
      badges: [
        {
          text: node._label,
          position: 'bottom',
          type: 'text',
          fill: '#ffffff',
          background: {
            fill: g6Utils.shadeColor(color, -40),
            padding: [2, 4],
            radius: 4,
          },
          fontSize: 9,
          offsetY: -nodeSize / 2 + 3,
        },
      ],
    },
  };
  /* eslint-enable no-underscore-dangle */

  if (g6Graph) {
    expandedNodes.value.clear();
    expansionData.value.clear();

    g6Graph.setData({ nodes: [nodeData as any], edges: [] });

    // Stop and restart layout for proper positioning
    g6Graph.stopLayout();
    g6Graph.layout();

    g6Graph.render();
    g6Graph.focusElement(nodeId);
  }

  isSearchVisible.value = false;
};

const counters = computed(() => {
  if (!graphData.value?.rows || !Array.isArray(graphData.value.rows))
    return { node: {}, rel: {}, total: { node: 0, rel: 0 } };

  const nodeCounts: Record<string, number> = {};
  const relCounts: Record<string, number> = {};

  /* eslint-disable no-underscore-dangle */
  graphData.value.rows.forEach((row: any) => {
    Object.values(row).forEach((item: any) => {
      if (item?._label && item?._id) {
        nodeCounts[item._label] = (nodeCounts[item._label] || 0) + 1;
      }
    });
  });
  /* eslint-enable no-underscore-dangle */

  return {
    node: nodeCounts,
    rel: relCounts,
    total: {
      node: Object.values(nodeCounts).reduce((a, b) => a + b, 0),
      rel: 0,
    },
  };
});

const initGraph = () => {
  const container = graphContainer.value;
  if (!container || !graphData.value) {
    return;
  }

  const { nodes, edges } = extractGraphData(graphData.value);

  if (nodes.length === 0) {
    return;
  }

  if (g6Graph) {
    g6Graph.destroy();
  }

  const width = container.offsetWidth || 800;
  const height = container.offsetHeight || 600;

  g6Graph = new Graph({
    container,
    width,
    height,
    layout: {
      type: 'd3-force',
      link: {
        distance: 150,
        strength: 0.5,
      },
      collide: {
        radius: (d: any) => {
          const size = d.size || 30;
          return size + 40; // Add extra space for labels below
        },
        strength: 1,
      },
      manyBody: {
        strength: -800,
      },
      center: {
        strength: 0.05,
      },
    },
    node: {
      type: 'circle',
      style: {
        labelFontSize: 10,
        labelPlacement: 'bottom',
        labelFill: '#ffffff',
        labelWordWrap: true,
        labelMaxLines: 3,
        labelLineHeight: 14,
        iconShape: 'circle',
        iconFontFamily: 'iconfont',
      },
      state: {
        active: {
          lineWidth: 3,
          stroke: '#1890FF',
        },
      },
    },
    edge: {
      style: {
        lineWidth: 2,
        stroke: '#e2e2e2',
        endArrow: true,
        labelFontSize: 10,
      },
    },
    behaviors: ['zoom-canvas', 'drag-canvas', 'drag-element-force'],
  });

  g6Graph.setData({ nodes, edges });
  g6Graph.render();

  g6Graph.on('node:click', (e: any) => {
    const nodeData = g6Graph!.getNodeData(e.target.id);
    handleNodeClick(nodeData);
  });

  g6Graph.on('node:dblclick', (e: any) => {
    const nodeData = g6Graph!.getNodeData(e.target.id);
    handleNodeDoubleClick(nodeData);
  });

  g6Graph.on('canvas:click', () => {
    selectedNode.value = null;
    isSidePanelOpen.value = false;
  });
};

const handleZoomIn = () => {
  if (g6Graph) g6Utils.zoomIn(g6Graph as any);
};

const handleZoomOut = () => {
  if (g6Graph) g6Utils.zoomOut(g6Graph as any);
};

const handleFitView = () => {
  if (g6Graph) g6Utils.fitToView(g6Graph as any);
};

watch(
  () => graphData.value,
  async (newData) => {
    if (newData) {
      await nextTick();
      if (graphContainer.value && graphContainer.value.offsetWidth > 0) {
        initGraph();
      }
    }
  },
);

onMounted(async () => {
  await nextTick();
  if (graphData.value && graphContainer.value && graphContainer.value.offsetWidth > 0) {
    initGraph();
  }
});

onUnmounted(() => {
  // Clear any pending click timeout
  if (clickTimeout !== null) {
    clearTimeout(clickTimeout);
    clickTimeout = null;
  }

  if (g6Graph) {
    g6Graph.destroy();
  }
});
</script>

<template>
  <div class="h-full flex flex-col bg-background">
    <div class="flex items-center justify-between px-4 py-3 border-b border-border">
      <div class="flex items-center gap-2">
        <Network class="h-5 w-5 text-foreground" />
        <code class="text-lg px-1 bg-muted rounded">acme-corp</code>
        <h2 class="text-lg font-medium text-foreground">Graph</h2>
      </div>

      <div class="flex items-center gap-2">
        <Button variant="ghost" size="sm" @click="isSchemaViewerVisible = !isSchemaViewerVisible">
          <Database class="h-4 w-4" />
        </Button>
        <Button variant="ghost" size="sm" @click="isSearchVisible = !isSearchVisible">
          <Search class="h-4 w-4" />
        </Button>
        <Button variant="ghost" size="sm" @click="isSidePanelOpen = !isSidePanelOpen">
          <Info class="h-4 w-4" />
        </Button>
        <Button variant="ghost" size="sm" @click="handleZoomIn">
          <ZoomIn class="h-4 w-4" />
        </Button>
        <Button variant="ghost" size="sm" @click="handleZoomOut">
          <ZoomOut class="h-4 w-4" />
        </Button>
        <Button variant="ghost" size="sm" @click="handleFitView">
          <Maximize2 class="h-4 w-4" />
        </Button>
      </div>
    </div>

    <div v-if="isLoading" class="flex-1 flex items-center justify-center">
      <div class="text-center space-y-2">
        <div
          class="animate-spin h-8 w-8 border-4 border-primary border-t-transparent rounded-full mx-auto"
        />
        <p class="text-sm text-muted-foreground">Loading namespace graph...</p>
      </div>
    </div>

    <div v-else-if="!graphData" class="flex-1 flex items-center justify-center">
      <Card class="max-w-md">
        <div class="p-6 text-center space-y-2">
          <Network class="h-12 w-12 mx-auto text-muted-foreground" />
          <h3 class="text-lg font-medium">No Data Available</h3>
          <p class="text-sm text-muted-foreground">
            Namespace graph data not found. Make sure the indexer has run.
          </p>
        </div>
      </Card>
    </div>

    <div v-else class="flex-1 relative" style="min-height: 600px">
      <div ref="graphContainer" class="w-full h-full" style="min-height: 600px" />

      <NamespaceGraphSidebar
        :is-open="isSidePanelOpen"
        :selected-node="selectedNode"
        :selected-properties="selectedProperties"
        :node-counters="counters.node"
        :total-nodes="counters.total.node"
        :get-node-color="getNodeColor"
        :is-expanded="isNodeExpanded"
        @close="isSidePanelOpen = !isSidePanelOpen"
        @expand="handleExpandNode"
        @collapse="handleCollapseNode"
      />

      <NamespaceGraphSearch
        :visible="isSearchVisible"
        :get-node-color="getNodeColor"
        :get-node-label-field="getNodeLabelField"
        :get-primary-key-for-label="getPrimaryKeyForLabel"
        @close="isSearchVisible = false"
        @node-selected="handleSearchNodeSelected"
      />

      <NamespaceGraphSchemaViewer
        :visible="isSchemaViewerVisible"
        :schema-data="schemaData"
        :get-node-color="getNodeColor"
        @close="isSchemaViewerVisible = false"
      />
    </div>
  </div>
</template>
