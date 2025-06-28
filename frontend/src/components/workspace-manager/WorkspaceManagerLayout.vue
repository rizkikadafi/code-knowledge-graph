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
import { Moon, Sun, Monitor } from 'lucide-vue-next'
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
        <!-- Responsive Header -->
        <header class="flex h-14 sm:h-16 shrink-0 items-center gap-2 border-b bg-background/95 backdrop-blur supports-[backdrop-filter]:bg-background/60 px-3 sm:px-4">
          <SidebarTrigger class="-ml-1" />
          <Separator orientation="vertical" class="mr-2 h-4" />
          <h1 class="font-semibold text-sm sm:text-base truncate flex-1">
            <span class="hidden sm:inline">Knowledge Graph Workspace Manager</span>
            <span class="sm:hidden">Workspace Manager</span>
          </h1>
          
          <!-- Theme Toggle -->
          <DropdownMenu>
            <DropdownMenuTrigger as-child>
              <Button variant="ghost" size="sm" class="h-8 w-8 p-0 flex-shrink-0">
                <Sun class="h-[1.2rem] w-[1.2rem] rotate-0 scale-100 transition-all dark:-rotate-90 dark:scale-0" />
                <Moon class="absolute h-[1.2rem] w-[1.2rem] rotate-90 scale-0 transition-all dark:rotate-0 dark:scale-100" />
                <span class="sr-only">Toggle theme</span>
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end">
              <DropdownMenuItem @click="mode = 'light'">
                <Sun class="mr-2 h-4 w-4" />
                Light
              </DropdownMenuItem>
              <DropdownMenuItem @click="mode = 'dark'">
                <Moon class="mr-2 h-4 w-4" />
                Dark
              </DropdownMenuItem>
              <DropdownMenuItem @click="mode = 'auto'">
                <Monitor class="mr-2 h-4 w-4" />
                System
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </header>
        
        <!-- Responsive Main Content -->
        <main class="flex-1 overflow-auto p-3 sm:p-4 lg:p-6">
          <div class="max-w-6xl mx-auto space-y-6 sm:space-y-8">
            <!-- Welcome Section -->
            <div class="text-center space-y-3 px-4">
              <h2 class="text-xl sm:text-2xl lg:text-3xl font-bold tracking-tight">
                Welcome to Knowledge Graph
              </h2>
              <p class="text-sm sm:text-base text-muted-foreground max-w-2xl mx-auto">
                Manage your workspaces and projects from the sidebar. Add new workspaces to get started.
              </p>
            </div>
            
            <!-- Feature Cards - Responsive Grid -->
            <div class="grid gap-4 sm:gap-6 md:grid-cols-2 lg:grid-cols-3">
              <div class="p-4 sm:p-6 border rounded-lg space-y-2 hover:bg-muted/50 dark:hover:bg-muted/30 transition-colors">
                <h3 class="font-semibold text-sm sm:text-base">Quick Start</h3>
                <p class="text-xs sm:text-sm text-muted-foreground">
                  Add your first workspace using the + button in the sidebar
                </p>
              </div>
              
              <div class="p-4 sm:p-6 border rounded-lg space-y-2 hover:bg-muted/50 dark:hover:bg-muted/30 transition-colors">
                <h3 class="font-semibold text-sm sm:text-base">Project Management</h3>
                <p class="text-xs sm:text-sm text-muted-foreground">
                  View and manage all your projects in one place
                </p>
              </div>
              
              <div class="p-4 sm:p-6 border rounded-lg space-y-2 hover:bg-muted/50 dark:hover:bg-muted/30 transition-colors md:col-span-2 lg:col-span-1">
                <h3 class="font-semibold text-sm sm:text-base">Real-time Updates</h3>
                <p class="text-xs sm:text-sm text-muted-foreground">
                  Track indexing progress and status in real-time
                </p>
              </div>
            </div>
          </div>
        </main>
      </SidebarInset>
    </SidebarProvider>
  </div>
</template> 