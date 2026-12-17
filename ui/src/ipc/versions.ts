import { invoke } from "@tauri-apps/api/core";

/** One downloadable game version, as listed by `bmac versions remote`. */
export type RemoteVersion = {
  name: string;
  code: number;
  beta: boolean;
  runsOnThisMac: boolean;
};

type RemoteVersionWire = {
  name: string;
  code: number;
  beta: boolean;
  runs_on_this_mac: boolean;
};

/**
 * The remote version list, newest first. With `all` false it holds only releases that run on
 * this Mac; with `all` true it holds every version, betas and unsupported ones included.
 * Rejects with the backend's error message as a string.
 */
export async function versionsRemote(all: boolean): Promise<RemoteVersion[]> {
  const versions = await invoke<RemoteVersionWire[]>("versions_remote", { all });
  return versions.map(({ name, code, beta, runs_on_this_mac }) => ({
    name,
    code,
    beta,
    runsOnThisMac: runs_on_this_mac,
  }));
}
