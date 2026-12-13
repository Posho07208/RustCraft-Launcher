import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AccountsState,
  AppConfig,
  Bootstrap,
  CatalogData,
  CatalogEntry,
  CreateInstanceRequest,
  DeviceCode,
  DownloadProgress,
  GithubStatus,
  HashResult,
  IconUpload,
  ImportInstanceRequest,
  InstallCatalogRequest,
  InstallProgress,
  InstalledVersion,
  InstanceEvent,
  InstanceView,
  JavaRuntime,
  MinecraftVersion,
  ModFile,
  PublishRequest,
  PublishResult,
  UpdateCheck,
  UpdateInstanceMetadata,
} from "./types";

/** Convierte cualquier error del backend en un mensaje legible. */
export function errorMessage(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  if (error && typeof error === "object") {
    const candidate = error as { message?: unknown; error?: unknown };
    if (typeof candidate.message === "string") return candidate.message;
    if (typeof candidate.error === "string") return candidate.error;
    try {
      return JSON.stringify(error);
    } catch {
      return "Error desconocido";
    }
  }
  return "Error desconocido";
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  return invoke<T>(command, args);
}

export const api = {
  bootstrap: () => call<Bootstrap>("get_bootstrap"),
  getConfig: () => call<AppConfig>("get_config"),
  saveConfig: (config: AppConfig) => call<AppConfig>("save_config", { config }),
  setActiveInstance: (id: string) => call<void>("set_active_instance", { id }),

  catalogGet: () => call<CatalogData>("catalog_get"),
  catalogRefresh: () => call<CatalogData>("catalog_refresh"),
  catalogValidateEntry: (entry: CatalogEntry) =>
    call<void>("catalog_validate_entry", { entry }),

  instances: () => call<InstanceView[]>("instance_list"),
  instance: (id: string) => call<InstanceView>("instance_get", { id }),
  createInstance: (request: CreateInstanceRequest) =>
    call<InstanceView>("instance_create", { request }),
  createFromCatalog: (request: InstallCatalogRequest) =>
    call<InstanceView>("instance_create_from_catalog", { request }),
  importInstance: (request: ImportInstanceRequest) =>
    call<InstanceView>("instance_import", { request }),
  updateMetadata: (id: string, patch: UpdateInstanceMetadata) =>
    call<InstanceView>("instance_update_metadata", { id, patch }),
  duplicateInstance: (id: string, name: string | null) =>
    call<InstanceView>("instance_duplicate", { id, name }),
  deleteInstance: (id: string) => call<void>("instance_delete", { id }),
  installInstance: (id: string) => call<InstanceView>("instance_install", { id }),
  updateInstance: (id: string) => call<InstanceView>("instance_update", { id }),
  launchInstance: (id: string) => call<number>("instance_launch", { id }),
  stopInstance: (id: string) => call<void>("instance_stop", { id }),
  mods: (id: string) => call<ModFile[]>("instance_mods", { id }),
  toggleMod: (id: string, relativePath: string, enabled: boolean) =>
    call<ModFile[]>("instance_mod_toggle", { id, relativePath, enabled }),
  deleteMod: (id: string, relativePath: string) =>
    call<ModFile[]>("instance_mod_delete", { id, relativePath }),
  addMod: (id: string, sourcePath: string) =>
    call<ModFile[]>("instance_mod_add", { id, sourcePath }),
  exportInstance: (id: string, format: string, destination: string) =>
    call<string>("instance_export", { id, format, destination }),
  refreshSize: (id: string) => call<number>("instance_refresh_size", { id }),

  minecraftVersions: (force = false) =>
    call<MinecraftVersion[]>("minecraft_versions", { force }),
  installedVersions: () => call<InstalledVersion[]>("installed_versions"),
  javaDetect: () => call<JavaRuntime[]>("java_detect"),
  javaProbe: (path: string) => call<JavaRuntime>("java_probe", { path }),
  javaInstall: (major: number) => call<JavaRuntime>("java_install", { major }),

  accounts: () => call<AccountsState>("accounts_list"),
  addOfflineAccount: (username: string) =>
    call<AccountsState>("accounts_add_offline", { username }),
  renameOfflineAccount: (id: string, username: string) =>
    call<AccountsState>("accounts_rename_offline", { id, username }),
  setActiveAccount: (id: string) => call<AccountsState>("accounts_set_active", { id }),
  removeAccount: (id: string) => call<AccountsState>("accounts_remove", { id }),
  authStart: () => call<DeviceCode>("auth_start"),
  authComplete: (deviceCode: string) => call<AccountsState>("auth_complete", { deviceCode }),

  githubStatus: () => call<GithubStatus>("github_status"),
  githubConnect: (token: string) => call<GithubStatus>("github_connect", { token }),
  githubDisconnect: () => call<GithubStatus>("github_disconnect"),
  githubUpdateConfig: (owner: string, repo: string, branch: string, catalogPath: string) =>
    call<GithubStatus>("github_update_config", { owner, repo, branch, catalogPath }),
  publish: (request: PublishRequest) => call<PublishResult>("catalog_publish", { request }),
  setRetired: (id: string, retired: boolean) =>
    call<PublishResult>("catalog_set_retired", { id, retired }),
  hashFile: (path: string) => call<HashResult>("hash_file", { path }),
  readIcon: (path: string) => call<IconUpload>("read_icon", { path }),

  cancelDownload: (id: string) => call<void>("download_cancel", { id }),
  cancelAllDownloads: () => call<void>("download_cancel_all"),

  updateCheck: () => call<UpdateCheck>("launcher_update_check"),
};

export interface BackendEvents {
  onDownload: (payload: DownloadProgress) => void;
  onInstall: (payload: InstallProgress) => void;
  onLog: (payload: { instanceId: string; line: string }) => void;
  onInstance: (payload: InstanceEvent) => void;
}

export async function subscribe(events: BackendEvents): Promise<() => void> {
  const unlisten: UnlistenFn[] = [];
  unlisten.push(await listen<DownloadProgress>("download-progress", (e) => events.onDownload(e.payload)));
  unlisten.push(await listen<InstallProgress>("install-progress", (e) => events.onInstall(e.payload)));
  unlisten.push(
    await listen<{ instanceId: string; line: string }>("install-log", (e) => events.onLog(e.payload)),
  );
  unlisten.push(await listen<InstanceEvent>("instance-event", (e) => events.onInstance(e.payload)));
  return () => unlisten.forEach((fn) => fn());
}

type DialogModule = typeof import("@tauri-apps/plugin-dialog");
export type { IconUpload, HashResult, DialogModule };

export async function pickFile(filters?: { name: string; extensions: string[] }[]): Promise<string | null> {
  const { open } = await import("@tauri-apps/plugin-dialog");
  const result = await open({ multiple: false, directory: false, filters });
  return typeof result === "string" ? result : null;
}

export async function pickDirectory(): Promise<string | null> {
  const { open } = await import("@tauri-apps/plugin-dialog");
  const result = await open({ multiple: false, directory: true });
  return typeof result === "string" ? result : null;
}

export async function pickSavePath(
  defaultPath: string,
  filters?: { name: string; extensions: string[] }[],
): Promise<string | null> {
  const { save } = await import("@tauri-apps/plugin-dialog");
  return save({ defaultPath, filters });
}

export async function openExternal(url: string): Promise<void> {
  const { openUrl } = await import("@tauri-apps/plugin-opener");
  await openUrl(url);
}

export async function revealFolder(path: string): Promise<void> {
  const { revealItemInDir } = await import("@tauri-apps/plugin-opener");
  await revealItemInDir(path);
}
