<script setup lang="ts">
import { ref, computed, reactive } from 'vue'
import { useMcpCall, useMcpBatch } from '@/hooks/api'
import { Button } from '@/components/ui/button'
import type { McpRequest } from '@/api/types'

const mcpMethod = ref('')
const mcpParams = ref('{}')
const batchRequests = ref<McpRequest[]>([])
const response = ref<unknown>(null)
const batchResponse = ref<unknown>(null)

const { mutate: callMcp, isPending: isMcpPending, error: mcpError } = useMcpCall()
const { mutate: callMcpBatch, isPending: isBatchPending, error: batchError } = useMcpBatch()

const canCallMcp = computed(() => mcpMethod.value.trim() && !isMcpPending.value)
const canCallBatch = computed(() => batchRequests.value.length > 0 && !isBatchPending.value)

const newBatchRequest = reactive({
  method: '',
  params: '{}',
})

const handleMcpCall = () => {
  if (!canCallMcp.value) return

  let params: Record<string, unknown> = {}
  try {
    if (mcpParams.value.trim()) {
      params = JSON.parse(mcpParams.value)
    }
  } catch (error) {
    console.error('Invalid JSON in params:', error)
    return
  }

  callMcp(
    {
      method: mcpMethod.value.trim(),
      params,
    },
    {
      onSuccess: (data) => {
        response.value = data
      },
    }
  )
}

const addToBatch = () => {
  if (!newBatchRequest.method.trim()) return

  let params: Record<string, unknown> = {}
  try {
    if (newBatchRequest.params.trim()) {
      params = JSON.parse(newBatchRequest.params)
    }
  } catch (error) {
    console.error('Invalid JSON in batch params:', error)
    return
  }

  batchRequests.value.push({
    method: newBatchRequest.method.trim(),
    params,
  })

  newBatchRequest.method = ''
  newBatchRequest.params = '{}'
}

const removeBatchRequest = (index: number) => {
  batchRequests.value.splice(index, 1)
}

const handleBatchCall = () => {
  if (!canCallBatch.value) return

  callMcpBatch(
    { requests: batchRequests.value },
    {
      onSuccess: (data) => {
        batchResponse.value = data
      },
    }
  )
}

const clearBatch = () => {
  batchRequests.value = []
  batchResponse.value = null
}

const formatJson = (obj: unknown) => {
  return JSON.stringify(obj, null, 2)
}
</script>

<template>
  <div class="p-4 border rounded-lg space-y-6">
    <h2 class="text-lg font-semibold">MCP Explorer</h2>
    
    <!-- Single MCP Call -->
    <div class="space-y-3">
      <h3 class="font-medium">Single MCP Call</h3>
      
      <div class="grid grid-cols-1 md:grid-cols-2 gap-3">
        <div>
          <label for="mcp-method" class="block text-sm font-medium mb-1">
            Method
          </label>
          <input
            id="mcp-method"
            v-model="mcpMethod"
            type="text"
            placeholder="tools/list"
            class="w-full px-3 py-2 border border-gray-300 rounded-md focus:outline-none focus:ring-2 focus:ring-blue-500 focus:border-transparent"
          />
        </div>
        
        <div>
          <label for="mcp-params" class="block text-sm font-medium mb-1">
            Parameters (JSON)
          </label>
          <input
            id="mcp-params"
            v-model="mcpParams"
            type="text"
            placeholder="{}"
            class="w-full px-3 py-2 border border-gray-300 rounded-md focus:outline-none focus:ring-2 focus:ring-blue-500 focus:border-transparent"
          />
        </div>
      </div>
      
      <Button 
        @click="handleMcpCall" 
        :disabled="!canCallMcp"
        :class="{ 'opacity-50': isMcpPending }"
      >
        {{ isMcpPending ? 'Calling...' : 'Call MCP' }}
      </Button>
      
      <div v-if="mcpError" class="text-sm text-red-600">
        Error: {{ mcpError.message }}
      </div>
      
      <div v-if="response" class="p-3 bg-gray-50 rounded-md">
        <div class="text-sm font-medium mb-2">Response:</div>
        <pre class="text-xs overflow-auto">{{ formatJson(response) }}</pre>
      </div>
    </div>
    
    <!-- Batch MCP Calls -->
    <div class="space-y-3 pt-4 border-t">
      <div class="flex items-center justify-between">
        <h3 class="font-medium">Batch MCP Calls</h3>
        <Button @click="clearBatch" size="sm" variant="outline">
          Clear Batch
        </Button>
      </div>
      
      <div class="grid grid-cols-1 md:grid-cols-3 gap-3">
        <div>
          <label for="batch-method" class="block text-sm font-medium mb-1">
            Method
          </label>
          <input
            id="batch-method"
            v-model="newBatchRequest.method"
            type="text"
            placeholder="resources/list"
            class="w-full px-3 py-2 border border-gray-300 rounded-md focus:outline-none focus:ring-2 focus:ring-blue-500 focus:border-transparent"
          />
        </div>
        
        <div>
          <label for="batch-params" class="block text-sm font-medium mb-1">
            Parameters (JSON)
          </label>
          <input
            id="batch-params"
            v-model="newBatchRequest.params"
            type="text"
            placeholder="{}"
            class="w-full px-3 py-2 border border-gray-300 rounded-md focus:outline-none focus:ring-2 focus:ring-blue-500 focus:border-transparent"
          />
        </div>
        
        <div class="flex items-end">
          <Button @click="addToBatch" size="sm" class="w-full">
            Add to Batch
          </Button>
        </div>
      </div>
      
      <div v-if="batchRequests.length > 0" class="space-y-2">
        <div class="text-sm font-medium">Batch Requests ({{ batchRequests.length }}):</div>
        <div class="space-y-1">
          <div 
            v-for="(request, index) in batchRequests" 
            :key="index"
            class="flex items-center justify-between p-2 bg-gray-50 rounded text-sm"
          >
            <span>{{ request.method }}</span>
            <Button @click="removeBatchRequest(index)" size="sm" variant="destructive">
              Remove
            </Button>
          </div>
        </div>
        
        <Button 
          @click="handleBatchCall" 
          :disabled="!canCallBatch"
          :class="{ 'opacity-50': isBatchPending }"
        >
          {{ isBatchPending ? 'Calling...' : 'Execute Batch' }}
        </Button>
      </div>
      
      <div v-if="batchError" class="text-sm text-red-600">
        Batch Error: {{ batchError.message }}
      </div>
      
      <div v-if="batchResponse" class="p-3 bg-gray-50 rounded-md">
        <div class="text-sm font-medium mb-2">Batch Response:</div>
        <pre class="text-xs overflow-auto">{{ formatJson(batchResponse) }}</pre>
      </div>
    </div>
  </div>
</template> 