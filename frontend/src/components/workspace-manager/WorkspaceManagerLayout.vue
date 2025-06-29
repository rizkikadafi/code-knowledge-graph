<script setup lang="ts">
import { ref, onMounted, onUnmounted } from 'vue'
import { useColorMode } from '@vueuse/core'
import { SidebarProvider, SidebarInset, SidebarTrigger } from '@/components/ui/sidebar'
import { Separator } from '@/components/ui/separator'
import { Button } from '@/components/ui/button'
import DropdownMenu from '@/components/ui/dropdown-menu/DropdownMenu.vue'
import DropdownMenuContent from '@/components/ui/dropdown-menu/DropdownMenuContent.vue'
import DropdownMenuItem from '@/components/ui/dropdown-menu/DropdownMenuItem.vue'
import DropdownMenuTrigger from '@/components/ui/dropdown-menu/DropdownMenuTrigger.vue'
import WorkspaceManagerSidebar from './WorkspaceManagerSidebar.vue'
import { Moon, Sun, Monitor, Folder, GitBranch, Activity } from 'lucide-vue-next'
import { useWorkspaceStream } from '@/hooks/api'

const isSmallScreen = ref(false)
const sidebarOpen = ref(true)

// Use @vueuse/core's useColorMode for better theme management
const mode = useColorMode()

const { startStream, stopStream } = useWorkspaceStream()

const checkScreenSize = () => {
  isSmallScreen.value = window.innerWidth < 768
  if (isSmallScreen.value) {
    sidebarOpen.value = false
  } else {
    sidebarOpen.value = true
  }
}

onMounted(() => {
  checkScreenSize()
  window.addEventListener('resize', checkScreenSize)
  startStream()
})

onUnmounted(() => {
  window.removeEventListener('resize', checkScreenSize)
  stopStream()
})
</script>

<template>
  <div class="h-screen flex bg-background">
    <SidebarProvider :open="sidebarOpen" @update:open="sidebarOpen = $event">
      <WorkspaceManagerSidebar />
      
      <SidebarInset class="flex-1 flex flex-col min-w-0">
        <!-- VS Code Style Header -->
        <header class="flex h-12 shrink-0 items-center gap-3 border-b border-border bg-background px-4">
          <SidebarTrigger class="-ml-1 h-6 w-6" />
          <Separator orientation="vertical" class="h-4" />
          <h1 class="text-sm font-medium text-foreground truncate flex-1">
            <span class="hidden sm:inline">Knowledge Graph Workspace Manager</span>
            <span class="sm:hidden">Workspace Manager</span>
          </h1>
          
          <!-- Theme Toggle with VS Code styling -->
          <DropdownMenu>
            <DropdownMenuTrigger as-child>
              <Button variant="ghost" size="sm" class="h-7 w-7 p-0 hover:bg-muted/60">
                <Sun class="h-4 w-4 rotate-0 scale-100 transition-all dark:-rotate-90 dark:scale-0" />
                <Moon class="absolute h-4 w-4 rotate-90 scale-0 transition-all dark:rotate-0 dark:scale-100" />
                <span class="sr-only">Toggle theme</span>
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" class="w-32">
              <DropdownMenuItem @click="mode = 'light'" class="text-xs">
                <Sun class="mr-2 h-3 w-3" />
                Light
              </DropdownMenuItem>
              <DropdownMenuItem @click="mode = 'dark'" class="text-xs">
                <Moon class="mr-2 h-3 w-3" />
                Dark
              </DropdownMenuItem>
              <DropdownMenuItem @click="mode = 'auto'" class="text-xs">
                <Monitor class="mr-2 h-3 w-3" />
                System
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </header>
        
        <!-- VS Code Style Main Content -->
        <main class="flex-1 overflow-auto p-6 bg-background">
          <div class="max-w-4xl mx-auto space-y-8">
            <!-- Welcome Section with VS Code styling -->
            <div class="space-y-4">
              <h2 class="text-2xl font-semibold text-foreground">
                Welcome to Knowledge Graph
              </h2>
              <p class="text-sm text-muted-foreground leading-relaxed max-w-2xl">
                Manage your workspaces and projects from the sidebar. Add new workspaces to get started with indexing and organizing your codebase.
              </p>
            </div>
            
            <!-- VS Code Style Feature Cards -->
            <div class="grid gap-4 md:grid-cols-2 lg:grid-cols-3">
              <!-- Quick Start Card -->
              <div class="group relative p-4 border border-border bg-card hover:bg-muted/30 transition-colors cursor-pointer rounded-sm">
                <div class="flex items-start gap-3">
                  <div class="flex h-8 w-8 items-center justify-center rounded bg-primary/10">
                    <Folder class="h-4 w-4 text-primary" />
                  </div>
                  <div class="space-y-1 flex-1">
                    <h3 class="text-sm font-medium text-foreground">Quick Start</h3>
                    <p class="text-xs text-muted-foreground leading-relaxed">
                      Add your first workspace using the + button in the sidebar to begin indexing
                    </p>
                  </div>
                </div>
              </div>
              
              <!-- Project Management Card -->
              <div class="group relative p-4 border border-border bg-card hover:bg-muted/30 transition-colors cursor-pointer rounded-sm">
                <div class="flex items-start gap-3">
                  <div class="flex h-8 w-8 items-center justify-center rounded bg-primary/10">
                    <GitBranch class="h-4 w-4 text-primary" />
                  </div>
                  <div class="space-y-1 flex-1">
                    <h3 class="text-sm font-medium text-foreground">Project Management</h3>
                    <p class="text-xs text-muted-foreground leading-relaxed">
                      View and manage all your projects in one centralized location
                    </p>
                  </div>
                </div>
              </div>
              
              <!-- Real-time Updates Card -->
              <div class="group relative p-4 border border-border bg-card hover:bg-muted/30 transition-colors cursor-pointer rounded-sm md:col-span-2 lg:col-span-1">
                <div class="flex items-start gap-3">
                  <div class="flex h-8 w-8 items-center justify-center rounded bg-primary/10">
                    <Activity class="h-4 w-4 text-primary" />
                  </div>
                  <div class="space-y-1 flex-1">
                    <h3 class="text-sm font-medium text-foreground">Real-time Updates</h3>
                    <p class="text-xs text-muted-foreground leading-relaxed">
                      Track indexing progress and status updates in real-time
                    </p>
                  </div>
                </div>
              </div>
            </div>
          </div>
        </main>
      </SidebarInset>
    </SidebarProvider>
  </div>
</template> 