import { invoke } from "@tauri-apps/api/core";

/** The launcher version reported by the Rust backend (launcher-core). */
export function appVersion(): Promise<string> {
  return invoke<string>("app_version");
}
