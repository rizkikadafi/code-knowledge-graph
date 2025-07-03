<script setup lang="ts">
import { ref, provide, onErrorCaptured } from 'vue';
import { Button } from '@/components/ui/button';

const error = ref<Error | null>(null);
const hasError = ref(false);

const resetError = () => {
  error.value = null;
  hasError.value = false;
};

const refreshPage = () => {
  // eslint-disable-next-line no-restricted-globals
  location.reload();
};

onErrorCaptured((err) => {
  error.value = err;
  hasError.value = true;
  // TODO: turn into logger
  console.error('Error caught by boundary:', err);
  return false; // Prevent error from propagating
});

provide('resetError', resetError);
</script>

<template>
  <div v-if="hasError" class="min-h-screen bg-gray-50 flex items-center justify-center">
    <div class="max-w-md w-full p-6 bg-white rounded-lg shadow-lg text-center">
      <div class="text-red-600 mb-4">
        <svg class="w-12 h-12 mx-auto" fill="none" stroke="currentColor" viewBox="0 0 24 24">
          <path
            stroke-linecap="round"
            stroke-linejoin="round"
            stroke-width="2"
            d="M12 9v2m0 4h.01m-6.938 4h13.856c1.54 0 2.502-1.667 1.732-2.5L13.732 4c-.77-.833-1.732-.833-2.5 0L4.268 18.5c-.77.833.192 2.5 1.732 2.5z"
          />
        </svg>
      </div>

      <h2 class="text-xl font-semibold text-gray-900 mb-2">Something went wrong</h2>

      <p class="text-gray-600 mb-4">
        An unexpected error occurred. Please try refreshing the page or contact the knowledge graph
        team if the problem persists.
      </p>

      <div class="text-sm text-gray-500 mb-4 p-3 bg-gray-50 rounded font-mono text-left">
        {{ error?.message || 'Unknown error' }}
      </div>

      <div class="flex gap-2 justify-center">
        <Button variant="outline" @click="resetError"> Try Again </Button>

        <Button @click="refreshPage"> Refresh Page </Button>
      </div>
    </div>
  </div>

  <slot v-else />
</template>
