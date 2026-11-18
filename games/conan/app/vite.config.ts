// The Conan window's build: Svelte, with vanilla-extract compiling the shared look and Conan's
// theme to plain CSS files, so the window's content-security policy needs no inline style.
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { vanillaExtractPlugin } from "@vanilla-extract/vite-plugin";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [svelte(), vanillaExtractPlugin()],
  clearScreen: false,
  server: { port: 5173, strictPort: true },
  build: { target: "es2022", outDir: "dist", emptyOutDir: true },
});
