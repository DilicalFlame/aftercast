import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

export default defineConfig({
  plugins: [svelte()],
  build: {
    target: "es2022", modulePreload: false, chunkSizeWarningLimit: 2000,
    rollupOptions: { input: ["index.html", "editor.html"] }, // the app, and the editor of one project (a frame in its tab)
  },
});
