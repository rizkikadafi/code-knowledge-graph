<script setup lang="ts">
import { computed } from 'vue';
import { useServerInfo, useHealth } from '@/hooks/api';
import { Button } from '@/components/ui/button';

const {
  data: serverInfo,
  isLoading: serverLoading,
  error: serverError,
  refetch: refetchServer,
} = useServerInfo();
const {
  data: health,
  isLoading: healthLoading,
  error: healthError,
  refetch: refetchHealth,
} = useHealth();

const isLoading = computed(() => serverLoading.value || healthLoading.value);
const hasError = computed(() => serverError.value || healthError.value);

const healthStatus = computed(() => {
  if (healthError.value) return 'error';
  if (health.value?.status === 'healthy') return 'healthy';
  if (health.value?.status === 'unhealthy') return 'unhealthy';
  return 'unknown';
});

const statusColor = computed(() => {
  switch (healthStatus.value) {
    case 'healthy':
      return 'text-green-600';
    case 'unhealthy':
      return 'text-red-600';
    case 'error':
      return 'text-red-600';
    default:
      return 'text-gray-600';
  }
});

const handleRefresh = () => {
  refetchServer();
  refetchHealth();
};
</script>

<template>
  <div class="p-4 border rounded-lg space-y-3">
    <div class="flex items-center justify-between">
      <h2 class="text-lg font-semibold">Server Status</h2>
      <Button :disabled="isLoading" size="sm" variant="outline" @click="handleRefresh">
        Refresh
      </Button>
    </div>

    <div v-if="isLoading" class="text-sm text-gray-600">Loading server information...</div>

    <div v-else-if="hasError" class="text-sm text-red-600">Failed to load server information</div>

    <div v-else class="space-y-2">
      <div class="flex justify-between text-sm">
        <span class="font-medium">Port:</span>
        <span>{{ serverInfo?.port }}</span>
      </div>

      <div class="flex justify-between text-sm">
        <span class="font-medium">Health:</span>
        <span :class="statusColor">
          {{ healthStatus }}
        </span>
      </div>

      <div v-if="health?.timestamp" class="flex justify-between text-sm">
        <span class="font-medium">Last Check:</span>
        <span class="text-gray-600">
          {{ new Date(health.timestamp).toLocaleTimeString() }}
        </span>
      </div>
    </div>
  </div>
</template>
