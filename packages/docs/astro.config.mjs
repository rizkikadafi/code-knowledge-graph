// @ts-check
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';

// @ts-ignore - Tailwind CSS v4 Vite plugin has type compatibility issues with newer Vite versions
import tailwindcss from '@tailwindcss/vite';

// https://astro.build/config
export default defineConfig({
  integrations: [
      starlight({
          title: 'GitLab Knowledge Graph',
          logo: {
              light: './src/assets/gkg-logo.png',
              dark: './src/assets/gkg-logo-white.png',
          },
			customCss: [
				'./src/styles/global.css',
			],
          social: [
              { 
                  icon: 'gitlab', 
                  label: 'GitLab', 
                  href: 'https://gitlab.com/gitlab-org/rust/knowledge-graph' 
              }
          ],
          sidebar: [
              {
                  label: 'Getting Started',
                  autogenerate: { directory: 'getting-started' },
              },
              {
                  label: 'CLI Reference',
                  autogenerate: { directory: 'cli' },
              },
          ],
      }),
	],

  vite: {
    // @ts-ignore - Tailwind CSS v4 plugin compatibility issue with Vite types
    plugins: [tailwindcss()],
  },
});