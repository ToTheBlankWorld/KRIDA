import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

/**
 * Development proxies the API to the local server so the browser sees one
 * origin, exactly as it does in production. `secure: false` is required because
 * the venue server presents a certificate from its own CA, which a developer's
 * browser does not trust.
 */
const target = process.env.KRIDA_DEV_SERVER ?? "https://127.0.0.1:8080";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  server: {
    port: 5173,
    strictPort: true,
    proxy: {
      "/api": { target, secure: false, changeOrigin: false, ws: true },
      "/healthz": { target, secure: false, changeOrigin: false },
    },
  },
  build: {
    target: "es2022",
    sourcemap: false,
    // The server's Content-Security-Policy is `font-src 'self'`. Vite inlines
    // assets under the limit as `data:` URLs, which that policy blocks, so every
    // font subset is emitted as a file under /assets instead.
    assetsInlineLimit: 0,
    // The entry chunk is the framework (React, the router, the query cache,
    // Radix and Zod). Splitting it into vendor chunks would not reduce what a
    // cold load downloads, only which file it arrives in; the size gate in
    // `pnpm bundle:check` is the ceiling that actually matters.
    chunkSizeWarningLimit: 600,
  },
  test: {
    environment: "jsdom",
    setupFiles: ["./src/test/setup.ts"],
    css: true,
    restoreMocks: true,
  },
});
