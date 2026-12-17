/**
 * The single switch for developer-only screens. The game download flow stays hidden from normal
 * users until ADR-005's distribution choices are made; every screen in that flow checks this.
 *
 * On when any of these holds at build time:
 * - the Vite dev server serves the UI (`pnpm tauri dev`, `pnpm -C ui dev`, Vitest);
 * - the Tauri CLI builds with `--debug`, which sets `TAURI_ENV_DEBUG=true` for the UI build;
 * - the UI is built with `VITE_BMAC_DEV=1`.
 *
 * The flags are read when the UI is bundled, so a variable set only when a release app starts has no effect.
 */
export type DevModeEnv = {
  readonly DEV?: boolean;
  readonly TAURI_ENV_DEBUG?: string;
  readonly VITE_BMAC_DEV?: string;
};

export function isDevMode(env: DevModeEnv = import.meta.env): boolean {
  return env.DEV === true || env.TAURI_ENV_DEBUG === "true" || env.VITE_BMAC_DEV === "1";
}
