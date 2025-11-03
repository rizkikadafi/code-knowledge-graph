<script setup lang="ts">
import { ref } from 'vue';
import { BookOpen, Copy, Check, ExternalLink } from 'lucide-vue-next';
import { Button } from '@/components/ui/button';
import DropdownMenu from '@/components/ui/dropdown-menu/DropdownMenu.vue';
import DropdownMenuContent from '@/components/ui/dropdown-menu/DropdownMenuContent.vue';
import DropdownMenuItem from '@/components/ui/dropdown-menu/DropdownMenuItem.vue';
import DropdownMenuTrigger from '@/components/ui/dropdown-menu/DropdownMenuTrigger.vue';
import DropdownMenuLabel from '@/components/ui/dropdown-menu/DropdownMenuLabel.vue';
import DropdownMenuSeparator from '@/components/ui/dropdown-menu/DropdownMenuSeparator.vue';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';

interface MCPConfig {
  name: string;
  configPath: string;
  config: string;
  docs: { label: string; url: string }[];
}

const configs: MCPConfig[] = [
  {
    name: 'GitLab Duo',
    configPath: '~/.gitlab/duo/mcp.json',
    config: `{
  "mcpServers": {
    "knowledge-graph": {
      "type": "local",
      "command": [
        "npx",
        "-y",
        "mcp-remote@latest",
        "https://kg-api.gitlab-knowledge-graph.michaelangelo.io/mcp",
        "--header",
        "X-Skip-Auth: true"
      ]
    }
  }
}`,
    docs: [
      {
        label: 'GitLab MCP Documentation',
        url: 'https://docs.gitlab.com/user/gitlab_duo/model_context_protocol/',
      },
      {
        label: 'GitLab MCP Clients Guide',
        url: 'https://docs.gitlab.com/user/gitlab_duo/model_context_protocol/mcp_clients/',
      },
    ],
  },
  {
    name: 'Claude Desktop',
    configPath: 'claude_desktop_config.json',
    config: `{
  "mcpServers": {
    "gitlab-knowledge-graph": {
      "command": "mise",
      "args": [
        "exec",
        "node@22",
        "--",
        "npx",
        "-y",
        "mcp-remote@latest",
        "https://kg-api.gitlab-knowledge-graph.michaelangelo.io/mcp",
        "--header",
        "X-Skip-Auth: true"
      ]
    }
  }
}`,
    docs: [
      {
        label: 'Claude Desktop MCP Setup',
        url: 'https://support.anthropic.com/en/articles/10949351-getting-started-with-model-context-protocol-mcp-on-claude-for-desktop',
      },
      {
        label: 'MCP Quickstart Guide',
        url: 'https://modelcontextprotocol.info/docs/quickstart/user/',
      },
    ],
  },
  {
    name: 'OpenCode',
    configPath: '~/.config/opencode/opencode.json',
    config: `{
  "mcp": {
    "gitlab-knowledge-graph": {
      "type": "local",
      "command": [
        "npx",
        "-y",
        "mcp-remote@latest",
        "https://kg-api.gitlab-knowledge-graph.michaelangelo.io/mcp",
        "--header",
        "X-Skip-Auth: true"
      ],
      "environment": {
        "NODE_TLS_REJECT_UNAUTHORIZED": "0"
      },
      "enabled": true
    }
  },
  "$schema": "https://opencode.ai/config.json"
}`,
    docs: [
      {
        label: 'OpenCode MCP Documentation',
        url: 'https://opencode.ai/docs/mcp-servers/',
      },
      {
        label: 'OpenCode Configuration Guide',
        url: 'https://opencode.ai/docs/config/',
      },
    ],
  },
  {
    name: 'Goose',
    configPath: '~/.config/goose/config.yaml',
    config: `GOOSE_PROVIDER: anthropic
GOOSE_MODEL: claude-sonnet-4-5-20250929
ANTHROPIC_HOST: https://api.anthropic.com
GOOSE_ENABLE_ROUTER: 'false'
GOOSE_CLI_MIN_PRIORITY: 0.2
extensions:
  extensionmanager:
    enabled: true
    type: platform
    name: Extension Manager
    description: Enable extension management tools for discovering, enabling, and disabling extensions
    bundled: true
    available_tools: []
  computercontroller:
    enabled: false
    type: builtin
    name: computercontroller
    description: General computer control tools that don't require you to be a developer or engineer.
    display_name: Computer Controller
    timeout: 300
    bundled: true
    available_tools: []
  knowledgegraph:
    enabled: true
    type: stdio
    name: knowledgegraph
    description: ''
    cmd: npx
    args:
    - -y
    - mcp-remote@latest
    - https://kg-api.gitlab-knowledge-graph.michaelangelo.io/mcp
    - --header
    - '"X-Skip-Auth:'
    - true"
    envs: {}
    env_keys:
    - NODE_TLS_REJECT_UNAUTHORIZED
    timeout: 30
    bundled: null
    available_tools: []`,
    docs: [
      {
        label: 'Goose Documentation',
        url: 'https://block.github.io/goose/',
      },
      {
        label: 'Goose MCP Extensions Guide',
        url: 'https://block.github.io/goose/docs/goose-architecture/',
      },
    ],
  },
];

const selectedConfig = ref<MCPConfig | null>(null);
const copiedStates = ref<Record<string, boolean>>({});

const showConfig = (config: MCPConfig) => {
  selectedConfig.value = config;
};

const copyToClipboard = async (text: string, configName: string) => {
  try {
    await navigator.clipboard.writeText(text);
    copiedStates.value[configName] = true;
    setTimeout(() => {
      copiedStates.value[configName] = false;
    }, 2000);
  } catch (err) {
    // Failed to copy - clipboard access might be restricted
  }
};
</script>

<template>
  <div>
    <DropdownMenu>
      <DropdownMenuTrigger as-child>
        <Button variant="ghost" size="sm" class="h-6 px-2 gap-1.5 hover:bg-muted/60">
          <BookOpen class="h-3 w-3" />
          <span class="text-xs">Setup MCP</span>
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" class="w-56">
        <DropdownMenuLabel class="text-xs">MCP Setup Guide</DropdownMenuLabel>
        <DropdownMenuSeparator />
        <DropdownMenuItem
          v-for="config in configs"
          :key="config.name"
          class="text-xs h-7 cursor-pointer"
          @click="showConfig(config)"
        >
          {{ config.name }}
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>

    <Dialog :open="selectedConfig !== null" @update:open="selectedConfig = null">
      <DialogContent class="!max-w-6xl sm:!max-w-6xl max-h-[80vh] overflow-y-auto">
        <DialogHeader>
          <DialogTitle class="flex items-center gap-2">
            {{ selectedConfig?.name }} MCP Setup
          </DialogTitle>
          <DialogDescription> Configure MCP for {{ selectedConfig?.name }} </DialogDescription>
        </DialogHeader>

        <div v-if="selectedConfig" class="space-y-4">
          <!-- Configuration Path -->
          <div>
            <h4 class="text-sm font-semibold mb-2">Configuration File</h4>
            <code
              class="block bg-muted px-3 py-2 rounded-md text-xs font-mono text-muted-foreground"
            >
              {{ selectedConfig.configPath }}
            </code>
          </div>

          <!-- Configuration Content -->
          <div>
            <div class="flex items-center justify-between mb-2">
              <h4 class="text-sm font-semibold">Configuration</h4>
              <Button
                variant="outline"
                size="sm"
                class="h-7 text-xs"
                @click="copyToClipboard(selectedConfig.config, selectedConfig.name)"
              >
                <Check v-if="copiedStates[selectedConfig.name]" class="h-3 w-3 mr-1" />
                <Copy v-else class="h-3 w-3 mr-1" />
                {{ copiedStates[selectedConfig.name] ? 'Copied!' : 'Copy' }}
              </Button>
            </div>
            <pre
              class="bg-muted px-3 py-3 rounded-md text-xs font-mono overflow-x-auto border border-border"
            ><code>{{ selectedConfig.config }}</code></pre>
          </div>

          <!-- Documentation Links -->
          <div>
            <h4 class="text-sm font-semibold mb-2">Documentation</h4>
            <div class="space-y-2">
              <a
                v-for="doc in selectedConfig.docs"
                :key="doc.url"
                :href="doc.url"
                target="_blank"
                rel="noopener noreferrer"
                class="flex items-center gap-2 text-xs text-primary hover:underline"
              >
                <ExternalLink class="h-3 w-3" />
                {{ doc.label }}
              </a>
            </div>
          </div>

          <!-- Setup Instructions -->
          <div class="mt-4 p-3 bg-muted/50 rounded-md border border-border">
            <h4 class="text-sm font-semibold mb-2">Setup Steps</h4>
            <ol class="list-decimal list-inside space-y-1 text-xs text-muted-foreground">
              <li>Locate or create the configuration file at the path shown above</li>
              <li>Copy the configuration content and paste it into the file</li>
              <li>Save the file and restart {{ selectedConfig.name }}</li>
              <li>The Knowledge Graph MCP server will be available to use</li>
            </ol>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  </div>
</template>
