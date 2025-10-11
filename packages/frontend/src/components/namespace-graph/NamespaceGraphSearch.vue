<script setup lang="ts">
import { ref, watch } from 'vue';
import { Search, X, Loader2 } from 'lucide-vue-next';
import { Card } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Button } from '@/components/ui/button';
import { Badge } from '@/components/ui/badge';
import { apiClient } from '@/api/client';

interface Props {
  visible: boolean;
  getNodeColor: (label: string) => string;
  getPrimaryKeyForLabel: (label: string) => string;
}

const props = defineProps<Props>();

const emit = defineEmits<{
  (e: 'close'): void;
  (e: 'node-selected', node: any): void;
}>();

const searchTerm = ref('');
const searchResults = ref<any[]>([]);
const isSearching = ref(false);

let debounceTimeout: ReturnType<typeof setTimeout>;

const performSearch = async () => {
  const term = searchTerm.value.trim();

  if (!term) {
    searchResults.value = [];
    return;
  }

  isSearching.value = true;

  try {
    const response = await apiClient.searchNamespaceGraph(term, 30);
    searchResults.value = response.nodes || [];
  } catch (_error) {
    searchResults.value = [];
  } finally {
    isSearching.value = false;
  }
};

watch(searchTerm, () => {
  clearTimeout(debounceTimeout);
  debounceTimeout = setTimeout(() => {
    performSearch();
  }, 300);
});

const clearSearch = () => {
  searchTerm.value = '';
  searchResults.value = [];
};

const handleClose = () => {
  clearSearch();
  emit('close');
};

const handleNodeClick = (node: any) => {
  emit('node-selected', node);
  handleClose();
};

const getNodeLabel = (node: any) => {
  /* eslint-disable-next-line no-underscore-dangle */
  const label = node._label || '';
  const primaryKey = props.getPrimaryKeyForLabel(label);
  return String(node[primaryKey] || node.name || node.title || node.username || 'Unknown');
};

const getNodeDescription = (node: any) => {
  return node.full_path || node.description || node.email || '';
};
</script>

<template>
  <div v-if="visible" class="absolute right-4 top-4 w-80 z-20 transition-all duration-300 ease-out">
    <Card class="shadow-lg border-2 bg-background/95 backdrop-blur-sm">
      <div class="p-4 space-y-3">
        <div class="flex items-center justify-between">
          <div class="flex items-center gap-2">
            <Search class="h-4 w-4" />
            <span class="font-medium">Search</span>
          </div>
          <Button variant="ghost" size="sm" class="h-6 w-6 p-0" @click="handleClose">
            <X class="h-3 w-3" />
          </Button>
        </div>

        <div class="relative">
          <Input
            v-model="searchTerm"
            placeholder="Search nodes..."
            class="pr-8 text-sm"
            autofocus
          />
          <Button
            v-if="searchTerm"
            variant="ghost"
            size="sm"
            class="absolute right-1 top-1/2 -translate-y-1/2 h-6 w-6 p-0"
            @click="clearSearch"
          >
            <X class="h-3 w-3" />
          </Button>
        </div>

        <div v-if="isSearching" class="flex items-center justify-center py-4">
          <Loader2 class="h-4 w-4 animate-spin text-muted-foreground" />
        </div>

        <div v-else-if="!searchTerm" class="text-center py-4 text-muted-foreground text-sm">
          Enter a search term
        </div>

        <div
          v-else-if="searchResults.length === 0"
          class="text-center py-4 text-muted-foreground text-sm"
        >
          No results found
        </div>

        <div v-else class="space-y-1 max-h-96 overflow-y-auto">
          <div
            v-for="(node, index) in searchResults"
            :key="index"
            class="p-2 border rounded cursor-pointer hover:bg-accent/50 transition-colors"
            @click="handleNodeClick(node)"
          >
            <div class="flex items-start gap-2">
              <div class="flex-1 min-w-0">
                <div class="flex items-center gap-2 mb-1">
                  <span class="font-medium text-sm truncate">{{ getNodeLabel(node) }}</span>
                  <Badge
                    variant="secondary"
                    class="text-xs"
                    :style="{ backgroundColor: getNodeColor(node._label) }"
                  >
                    {{ node._label }}
                  </Badge>
                </div>
                <p v-if="getNodeDescription(node)" class="text-xs text-muted-foreground truncate">
                  {{ getNodeDescription(node) }}
                </p>
              </div>
            </div>
          </div>
        </div>
      </div>
    </Card>
  </div>
</template>
