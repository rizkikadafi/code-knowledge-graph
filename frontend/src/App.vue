<script setup lang="ts">
import ServerStatus from '@/components/ServerStatus.vue'
import WorkspaceManager from '@/components/WorkspaceManager.vue'
import McpExplorer from '@/components/McpExplorer.vue'
</script>

<template>
  <div class="min-h-screen bg-gray-50">
    <div class="container mx-auto p-6">
      <div class="mb-8">
        <h1 class="text-3xl font-bold text-gray-900 mb-2">Knowledge Graph</h1>
        <p class="text-gray-600">Workspace indexing and management dashboard</p>
      </div>
      
      <div class="grid grid-cols-1 lg:grid-cols-2 gap-6 mb-6">
        <ServerStatus />
        <WorkspaceManager />
      </div>
      
      <div class="grid grid-cols-1 gap-6">
        <McpExplorer />
      </div>
    </div>
  </div>
</template>