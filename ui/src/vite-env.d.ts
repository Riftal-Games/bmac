/// <reference types="vite/client" />

interface ImportMetaEnv {
  readonly VITE_BMAC_E2E?: string;
  readonly VITE_BMAC_DEV?: string;
  readonly TAURI_ENV_DEBUG?: string;
}
