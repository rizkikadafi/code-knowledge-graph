import { createApp } from 'vue'
import { VueQueryPlugin } from '@tanstack/vue-query'
import { queryClient } from '@/lib/query'
import './style.css'
import App from './App.vue'

const app = createApp(App)

app.use(VueQueryPlugin, {
  queryClient,
})

app.mount('#app')
