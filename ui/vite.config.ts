import { loadEnv } from "vite";
import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

const envPrefix = ["VITE_", "TAURI_ENV_"];

/**
 * Whether this build shows the developer-only screens. The game download flow stays hidden from normal users until
 * ADR-005's distribution choices are made. On when any of these holds:
 * - the Vite dev server or Vitest serves the UI (any mode but `production`);
 * - the Tauri CLI builds with `--debug`, which sets `TAURI_ENV_DEBUG=true` for the UI build;
 * - the UI is built with `VITE_BMAC_DEV=1`.
 *
 * It becomes the constant `__BMAC_DEV__`, so a release bundle drops the developer screens' code. A variable set only
 * when a release app starts has no effect.
 */
export function developerBuild(mode: string, env: Record<string, string | undefined>): boolean {
  return mode !== "production" || env.TAURI_ENV_DEBUG === "true" || env.VITE_BMAC_DEV === "1";
}

// Tauri expects a fixed port and fails if it is taken, rather than silently moving.
export default defineConfig(({ mode }) => ({
  plugins: [react(), tailwindcss()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  envPrefix,
  define: {
    __BMAC_DEV__: JSON.stringify(developerBuild(mode, loadEnv(mode, process.cwd(), envPrefix))),
  },
  build: {
    target: "safari17",
    sourcemap: true,
  },
  test: {
    environment: "jsdom",
    setupFiles: ["./src/test/setup.ts"],
    css: false,
    // Above the 5 s that src/test/setup.ts gives Testing Library's waits, so a wait that runs out reports what it
    // was waiting for instead of the test's own timeout firing first.
    testTimeout: 15_000,
  },
}));
