import { createApp } from 'vue';
import { VueQueryPlugin, QueryClient } from '@tanstack/vue-query';
import './style.css';
import App from './App.vue';

const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      retry: 2,
      staleTime: 30000,
    },
  },
});

const app = createApp(App);
app.use(VueQueryPlugin, { queryClient });

window.addEventListener('message', (event) => {
  // Validate origin for security
  if (!event.origin.startsWith('vscode-webview://')) {
    return;
  }

  if (event.data.type === 'themeChange') {
    const { theme } = event.data;

    // Validate theme data structure
    if (
      theme &&
      typeof theme === 'object' &&
      typeof theme.kind === 'string' &&
      typeof theme.name === 'string'
    ) {
      document.documentElement.setAttribute('data-vscode-theme-kind', theme.kind);
      document.documentElement.setAttribute('data-vscode-theme-name', theme.name);
    }
  }
});

app.mount('#app');
