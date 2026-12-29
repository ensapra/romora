import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { fileURLToPath } from "node:url";
import { focusShown } from "../scripts/lib/focus-shown.mjs";

// Builds a static, self-contained preview of the UI into build-preview/.
export default defineConfig({
  root: fileURLToPath(new URL(".", import.meta.url)),
  base: "./",
  plugins: [svelte()],
  css: { postcss: { plugins: [focusShown()] } },
  resolve: {
    alias: { $lib: fileURLToPath(new URL("../src/lib", import.meta.url)) },
  },
  build: {
    outDir: fileURLToPath(new URL("../build-preview", import.meta.url)),
    emptyOutDir: true,
  },
});
