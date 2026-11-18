// The Conan window's build: Svelte, with vanilla-extract compiling the shared look and Conan's
// theme to plain CSS files, so the window's content-security policy needs no inline style.
import { realpathSync } from "node:fs";
import { fileURLToPath } from "node:url";

import { svelte } from "@sveltejs/vite-plugin-svelte";
import { vanillaExtractPlugin } from "@vanilla-extract/vite-plugin";
import { defineConfig, type Plugin } from "vite";

// This folder, as the filesystem spells it. Vite names modules by their real paths ("C:/…"). A
// root spelled otherwise ("c:/…", as a terminal may hand the folder over) leaves vanilla-extract
// unable to match the two: it compiles the class names and drops all of their CSS without a word
// (@vanilla-extract/vite-plugin 5.2.6 on Vite 7.3.7, 2026-11-17).
const root = realpathSync.native(fileURLToPath(new URL(".", import.meta.url)));

/** A window without its stylesheet never counts as built: whatever drops the CSS, the build fails. */
const styled: Plugin = {
  name: "mosaic-window-styled",
  apply: "build",
  generateBundle(_, bundle) {
    if (!Object.keys(bundle).some((file) => file.endsWith(".css"))) {
      this.error("The window's build produced no stylesheet, so it would show unstyled. vanilla-extract compiled no CSS.");
    }
  },
};

export default defineConfig({
  root,
  plugins: [svelte(), vanillaExtractPlugin(), styled],
  clearScreen: false,
  server: { port: 5173, strictPort: true },
  build: { target: "es2022", outDir: "dist", emptyOutDir: true },
});
