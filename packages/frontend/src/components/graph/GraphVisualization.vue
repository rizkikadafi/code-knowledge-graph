<script setup lang="ts">
import { ref, onMounted, onUnmounted, computed, watch, nextTick } from 'vue';
import { useQuery } from '@tanstack/vue-query';
import { useColorMode } from '@vueuse/core';
import Sigma from 'sigma';
import Graph from 'graphology';
import { circular } from 'graphology-layout';
import { Network } from 'lucide-vue-next';
import type { GraphInitialSuccessResponse, GraphInitialQueryRequest, TypedGraphNode } from '@gitlab-org/gkg';
import GraphControls from './GraphControls.vue';
import GraphLegend from './GraphLegend.vue';
import GraphStateOverlay from './GraphStateOverlay.vue';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';

interface Props {
  projectPath: string;
  workspaceFolderPath: string;
}

const props = defineProps<Props>();
const colorMode = useColorMode();

const graphContainer = ref<HTMLElement>();
let sigmaInstance: Sigma | null = null;

const isFullscreen = ref(false);
const isDark = computed(() => colorMode.value === 'dark');

const themeColors = {
  dark: {
    node: {
      DirectoryNode: '#fbbf24', // Brighter amber for directories
      FileNode: '#34d399', // Brighter emerald for files
      DefinitionNode: '#a78bfa', // Brighter violet for definitions
      default: '#9ca3af',
    },
    edge: '#6b7280', // Much brighter gray for visibility
    edgeHover: '#f3f4f6', // Bright foreground for hover
    text: 'oklch(0.85 0 276)', // Foreground from theme
    background: 'oklch(0.24 0 0)', // Card from theme
    hoverBackground: 'oklch(0.32 0 277)', // Accent from theme
    border: 'oklch(0.48 0 0)', // Ring from theme
  },
  light: {
    node: {
      DirectoryNode: '#f59e0b', // Standard amber
      FileNode: '#10b981', // Standard emerald
      DefinitionNode: '#8b5cf6', // Standard violet
      default: '#6b7280',
    },
    edge: '#9ca3af', // Better visibility in light mode
    edgeHover: '#374151', // Darker for hover contrast
    text: 'oklch(0.145 0 0)', // Foreground from theme
    background: 'oklch(1 0 0)', // Card from theme
    hoverBackground: 'oklch(0.97 0 0)', // Accent from theme
    border: 'oklch(0.708 0 0)', // Ring from theme
  },
};

const currentTheme = computed(() => (isDark.value ? themeColors.dark : themeColors.light));

const fetchGraphData = async (): Promise<GraphInitialSuccessResponse> => {
  const queryParams: GraphInitialQueryRequest = {
    directory_limit: 20,
    file_limit: 100,
    definition_limit: 500,
  };
  
  const url = new URL(`/api/graph/initial/${encodeURIComponent(props.workspaceFolderPath)}/${encodeURIComponent(props.projectPath)}`, window.location.origin);
  if (queryParams.directory_limit !== null) url.searchParams.set('directory_limit', queryParams.directory_limit.toString());
  if (queryParams.file_limit !== null) url.searchParams.set('file_limit', queryParams.file_limit.toString());
  if (queryParams.definition_limit !== null) url.searchParams.set('definition_limit', queryParams.definition_limit.toString());
  
  const response = await fetch(url, {
    method: 'GET',
    headers: { 'Content-Type': 'application/json' },
  });
  if (!response.ok) {
    const errorBody = await response.text();
    throw new Error(`Failed to fetch graph data: ${response.statusText} - ${errorBody}`);
  }
  const result = await response.json();
  return result;
};

const {
  data: initialGraphData,
  isLoading: isQueryLoading,
  error: queryError,
  refetch,
} = useQuery({
  queryKey: ['graph-initial', props.projectPath, props.workspaceFolderPath],
  queryFn: fetchGraphData,
  enabled: computed(() => Boolean(props.projectPath) && Boolean(props.workspaceFolderPath)),
});

const hasData = computed(() => initialGraphData.value && initialGraphData.value.nodes.length > 0);
const nodeCount = computed(() => initialGraphData.value?.nodes.length || 0);
const relationshipCount = computed(() => initialGraphData.value?.relationships.length || 0);

const getNodeColor = (nodeType: string): string => {
  return (
    currentTheme.value.node[nodeType as keyof typeof currentTheme.value.node] ||
    currentTheme.value.node.default
  );
};

const getNodeSize = (nodeType: string): number => {
  switch (nodeType) {
    case 'DirectoryNode':
      return 8;
    case 'FileNode':
      return 6;
    case 'DefinitionNode':
      return 4;
    default:
      return 5;
  }
};

const clearGraph = () => {
  if (sigmaInstance) {
    sigmaInstance.kill();
    sigmaInstance = null;
  }
  if (graphContainer.value) {
    graphContainer.value.innerHTML = '';
  }
};

const initializeGraph = async () => {
  if (!graphContainer.value || !initialGraphData.value) return;
  clearGraph();
  await nextTick();

  const graph = new Graph({ multi: false, allowSelfLoops: false });
  initialGraphData.value.nodes.forEach((node: TypedGraphNode) => {
    graph.addNode(node.id, {
      label: node.label,
      size: getNodeSize(node.node_type),
      color: getNodeColor(node.node_type),
      nodeType: node.node_type,
      properties: node.properties,
      highlighted: false,
      x: Math.random() * 100,
      y: Math.random() * 100,
    });
  });
  initialGraphData.value.relationships.forEach((rel) => {
    if (graph.hasNode(rel.source) && graph.hasNode(rel.target)) {
      try {
        graph.addEdge(rel.source, rel.target, {
          size: 1,
          color: currentTheme.value.edge,
          type: 'arrow',
          highlighted: false,
        });
      } catch (e) {
        /* empty */
      }
    }
  });

  if (graph.order > 0) {
    circular.assign(graph);
    if (graph.order > 1) {
      const { default: forceAtlas2 } = await import('graphology-layout-forceatlas2');
      const settings = forceAtlas2.inferSettings(graph);
      forceAtlas2.assign(graph, { iterations: 100, settings });
    }
  }

  sigmaInstance = new Sigma(graph, graphContainer.value, {
    renderLabels: true,
    renderEdgeLabels: false,
    defaultNodeColor: currentTheme.value.node.default,
    defaultEdgeColor: currentTheme.value.edge,
    labelColor: { color: currentTheme.value.text },
    labelFont: 'Inter, system-ui, sans-serif',
    labelSize: 12,
    labelWeight: '500',
    nodeReducer: (_, data) => {
      const res = { ...data };
      if (data.highlighted) {
        res.size = data.size * 1.3;
        res.zIndex = 1;
      }
      return res;
    },
    edgeReducer: (_, data) => {
      const res = { ...data };
      if (data.highlighted) {
        res.color = currentTheme.value.edgeHover;
        res.size = 3;
        res.zIndex = 1;
      }
      return res;
    },
    defaultDrawNodeHover: (context, data, settings) => {
      const size = settings?.nodeReducer?.(data as any, settings) || 0;

      // Draw hover background circle
      const ctx = context as CanvasRenderingContext2D;
      ctx.fillStyle = currentTheme.value.hoverBackground;
      ctx.beginPath();
      ctx.arc(data.x, data.y, (size as number) + 4, 0, Math.PI * 2);
      ctx.fill();

      // Draw node border
      ctx.strokeStyle = currentTheme.value.border;
      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.arc(data.x, data.y, (size as number) + 1, 0, Math.PI * 2);
      ctx.stroke();

      // Draw the node itself with slight glow
      ctx.fillStyle = data.color;
      ctx.shadowColor = data.color;
      ctx.shadowBlur = 8;
      ctx.beginPath();
      ctx.arc(data.x, data.y, (size as number) + 1, 0, Math.PI * 2);
      ctx.fill();

      // Reset shadow
      ctx.shadowColor = 'transparent';
      ctx.shadowBlur = 0;
    },
    defaultDrawNodeLabel: (context, data, settings) => {
      if (!data.label) return;

      const size = settings.labelSize;
      const font = settings.labelFont;
      const weight = settings.labelWeight;

      const ctx = context as CanvasRenderingContext2D;
      ctx.font = `${weight} ${size}px ${font}`;
      ctx.fillStyle = currentTheme.value.text;
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';

      // Add text shadow for better readability
      ctx.shadowColor = isDark.value ? 'rgba(0, 0, 0, 0.9)' : 'rgba(255, 255, 255, 0.9)';
      ctx.shadowBlur = 4;
      ctx.shadowOffsetX = 1;
      ctx.shadowOffsetY = 1;

      ctx.fillText(data.label, data.x, data.y + data.size + 15);

      // Reset shadow
      ctx.shadowColor = 'transparent';
      ctx.shadowBlur = 0;
      ctx.shadowOffsetX = 0;
      ctx.shadowOffsetY = 0;
    },
  });

  // Add edge hover effects
  let hoveredEdge: string | null = null;

  sigmaInstance.on('enterEdge', ({ edge }) => {
    hoveredEdge = edge;
    // Highlight the edge and connected nodes
    sigmaInstance?.getGraph().updateEdgeAttribute(edge, 'highlighted', true as any);

    // Highlight connected nodes
    const sourceNode = sigmaInstance?.getGraph().source(edge);
    const targetNode = sigmaInstance?.getGraph().target(edge);

    if (sourceNode) {
      sigmaInstance?.getGraph().updateNodeAttribute(sourceNode, 'highlighted', true as any);
    }
    if (targetNode) {
      sigmaInstance?.getGraph().updateNodeAttribute(targetNode, 'highlighted', true as any);
    }

    sigmaInstance?.refresh();
  });

  sigmaInstance.on('leaveEdge', ({ edge }) => {
    if (hoveredEdge === edge) {
      hoveredEdge = null;
      // Reset edge styling
      sigmaInstance?.getGraph().updateEdgeAttribute(edge, 'highlighted', false as any);

      // Reset connected nodes
      const sourceNode = sigmaInstance?.getGraph().source(edge);
      const targetNode = sigmaInstance?.getGraph().target(edge);

      if (sourceNode) {
        sigmaInstance?.getGraph().updateNodeAttribute(sourceNode, 'highlighted', false as any);
      }
      if (targetNode) {
        sigmaInstance?.getGraph().updateNodeAttribute(targetNode, 'highlighted', false as any);
      }

      sigmaInstance?.refresh();
    }
  });
};

const zoomIn = () => sigmaInstance?.getCamera().animatedZoom({ duration: 200 });
const zoomOut = () => sigmaInstance?.getCamera().animatedUnzoom({ duration: 200 });
const resetView = () => sigmaInstance?.getCamera().animatedReset({ duration: 200 });
const toggleFullscreen = () => {
  isFullscreen.value = !isFullscreen.value;
  setTimeout(() => sigmaInstance?.refresh(), 100);
};

watch(
  () => props.projectPath,
  () => {
    clearGraph();
    refetch();
  },
);

watch(isDark, () => {
  if (initialGraphData.value) initializeGraph();
});

watch(initialGraphData, (newData) => {
  if (newData) initializeGraph();
});

onMounted(() => {
  if (initialGraphData.value) initializeGraph();
});

onUnmounted(() => clearGraph());
</script>

<template>
  <Card class="w-full" :class="{ 'fixed inset-4 z-50': isFullscreen }">
    <CardHeader>
      <div class="flex flex-col sm:flex-row items-start sm:items-center justify-between gap-4">
        <div class="flex-1">
          <CardTitle class="flex items-center gap-2">
            <Network class="h-5 w-5" />
            Project Graph
          </CardTitle>
          <CardDescription class="mt-1">
            Interactive visualization of {{ props.projectPath }} in {{ props.workspaceFolderPath }}
          </CardDescription>
        </div>
        <GraphControls
          :is-loading="isQueryLoading"
          :has-data="hasData || false"
          @zoom-in="zoomIn"
          @zoom-out="zoomOut"
          @reset-view="resetView"
          @toggle-fullscreen="toggleFullscreen"
          @refresh="refetch"
        />
      </div>
    </CardHeader>
    <CardContent class="relative">
      <div
        ref="graphContainer"
        class="w-full bg-card border border-border rounded-lg overflow-hidden transition-all graph-container"
        :class="[isFullscreen ? 'h-[calc(100vh-12rem)]' : 'h-96', { 'opacity-20': isQueryLoading }]"
      />
      <GraphStateOverlay
        :is-loading="isQueryLoading"
        :error="queryError"
        :has-data="hasData || false"
        @refresh="refetch"
      />
      <div v-if="hasData" class="mt-4 space-y-3">
        <div class="flex flex-wrap items-center gap-x-4 gap-y-2 text-sm text-muted-foreground">
          <span>{{ nodeCount }} nodes</span>
          <span>{{ relationshipCount }} relationships</span>
        </div>
        <GraphLegend :get-node-color="getNodeColor" />
      </div>
    </CardContent>
  </Card>
</template>

<style scoped>
.fixed.inset-0 {
  background: hsl(var(--background)) !important;
  border: 1px solid hsl(var(--border));
  box-shadow:
    0 20px 25px -5px rgba(0, 0, 0, 0.1),
    0 10px 10px -5px rgba(0, 0, 0, 0.04);
  /* Ensure solid background overlay */
  backdrop-filter: blur(8px);
  position: relative;
  z-index: 50;
}

.fixed.inset-0::before {
  content: '';
  position: absolute;
  inset: 0;
  background: hsl(var(--background));
  opacity: 0.95;
  z-index: -1;
  border-radius: inherit;
}

:global(.dark) .fixed.inset-0 {
  box-shadow:
    0 20px 25px -5px rgba(0, 0, 0, 0.4),
    0 10px 10px -5px rgba(0, 0, 0, 0.2);
}

.graph-container {
  position: relative;
  background: linear-gradient(135deg, hsl(var(--card)) 0%, hsl(var(--muted) / 0.3) 100%);
}

.graph-container canvas {
  border-radius: inherit;
}

/* Ensure sigma canvas respects the container's background */
.graph-container canvas:first-child {
  background: transparent !important;
}

/* Dark mode gradient enhancement */
:global(.dark) .graph-container {
  background: linear-gradient(135deg, hsl(var(--card)) 0%, hsl(var(--accent) / 0.2) 100%);
}
</style>
