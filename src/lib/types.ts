// Tipos espejo de los DTO de Rust (src-tauri/src/models.rs).
// Mantener en sincronía: los nombres usan camelCase.

export type LoaderKind = "vanilla" | "fabric" | "forge" | "neoforge" | "quilt";
export type PackFormat = "none" | "mrpack" | "zip";
export type InstanceState = "created" | "installing" | "ready" | "error";
export type CatalogSource = "remote" | "cache" | "seed";

export interface GithubConfig {
  owner: string;
  repo: string;
  branch: string;
  catalogPath: string;
  login: string | null;
  loginName: string | null;
}

export interface AuthConfig {
  clientId: string;
  tenant: string;
}

export interface AppConfig {
  schemaVersion: number;
  activeInstance: string | null;
  gameDir: string;
  javaPath: string | null;
  autoJava: boolean;
  memoryMb: number;
  minMemoryMb: number;
  jvmArgs: string;
  width: number;
  height: number;
  fullscreen: boolean;
  closeOnLaunch: boolean;
  downloadConcurrency: number;
  downloadLimitKbps: number;
  catalogUrl: string;
  catalogAutoRefresh: boolean;
  lastCatalogCheck: string | null;
  showSnapshots: boolean;
  language: string;
  github: GithubConfig;
  auth: AuthConfig;
  updatesRepo: string;
  firstRun: boolean;
  /** Solo lectura: las cuentas se modifican con los comandos `accounts_*` de Rust. */
  accounts: StoredAccount[];
  activeAccount: string | null;
}

export interface NewsItem {
  id: string;
  title: string;
  body: string;
  date: string;
  url: string | null;
  pinned: boolean;
}

export interface CatalogLatest {
  version: string;
  minecraft: string;
  loader: LoaderKind;
  loaderVersion: string | null;
  updatedAt: string;
  size: number;
  javaMajor: number | null;
}

export interface CatalogSummary {
  id: string;
  name: string;
  summary: string;
  author: string;
  icon: string | null;
  tags: string[];
  featured: boolean;
  retired: boolean;
  latest: CatalogLatest;
  detail: string;
  updatedAt: string;
}

export interface CatalogIndex {
  schemaVersion: number;
  generatedAt: string;
  news: NewsItem[];
  modpacks: CatalogSummary[];
}

export interface CatalogLink {
  label: string;
  url: string;
}

export interface PackVersion {
  version: string;
  minecraft: string;
  loader: LoaderKind;
  loaderVersion: string | null;
  format: PackFormat;
  downloadUrl: string | null;
  fileName: string | null;
  sha256: string | null;
  size: number | null;
  changelog: string;
  releasedAt: string;
  javaMajor: number | null;
}

export interface CatalogEntry {
  id: string;
  name: string;
  description: string;
  author: string;
  icon: string | null;
  tags: string[];
  featured: boolean;
  retired: boolean;
  links: CatalogLink[];
  versions: PackVersion[];
}

export interface CatalogData {
  schemaVersion: number;
  source: CatalogSource;
  sourceUrl: string | null;
  fetchedAt: string;
  index: CatalogIndex;
  details: Record<string, CatalogEntry>;
  warning: string | null;
}

export interface LaunchOverrides {
  memoryMb: number | null;
  javaPath: string | null;
  jvmArgs: string | null;
  width: number | null;
  height: number | null;
  fullscreen: boolean | null;
}

export interface InstanceSource {
  format: PackFormat;
  catalogId: string | null;
  catalogVersion: string | null;
  downloadUrl: string | null;
  fileName: string | null;
  sha256: string | null;
  size: number | null;
  localArchive: string | null;
  managedFiles: string[];
}

export interface Instance {
  id: string;
  name: string;
  description: string;
  author: string;
  version: string;
  mcVersion: string;
  loader: LoaderKind;
  loaderVersion: string | null;
  minecraftVersionId: string | null;
  javaMajorRequired: number | null;
  icon: string | null;
  createdAt: string;
  updatedAt: string;
  state: InstanceState;
  lastError: string | null;
  gameDir: string;
  instanceDir: string;
  source: InstanceSource;
  overrides: LaunchOverrides;
  playTimeSeconds: number;
  lastPlayedAt: string | null;
  sizeBytes: number;
}

export interface UpdateInfo {
  latestVersion: string;
  latestMc: string;
  latestLoader: LoaderKind;
  latestLoaderVersion: string | null;
  changelog: string;
  releasedAt: string;
  sha256: string | null;
  size: number | null;
}

export interface InstanceView extends Instance {
  update: UpdateInfo | null;
  modsCount: number;
}

export interface CreateInstanceRequest {
  name: string;
  description: string;
  mcVersion: string;
  loader: LoaderKind;
  loaderVersion: string | null;
  icon: string | null;
  memoryMb: number | null;
}

export interface ImportInstanceRequest {
  sourcePath: string;
  name: string | null;
  description: string | null;
  author: string | null;
  version: string | null;
  mcVersion: string | null;
  loader: LoaderKind | null;
  loaderVersion: string | null;
}

export interface InstallCatalogRequest {
  modpackId: string;
  version: string | null;
}

export interface UpdateInstanceMetadata {
  name?: string | null;
  description?: string | null;
  author?: string | null;
  version?: string | null;
  icon?: string | null;
  memoryMb?: number | null;
  javaPath?: string | null;
  jvmArgs?: string | null;
  width?: number | null;
  height?: number | null;
  fullscreen?: boolean | null;
}

export interface MinecraftVersion {
  id: string;
  kind: string;
  releaseTime: string;
  sha1: string;
  url: string;
}

export interface JavaRuntime {
  path: string;
  version: string;
  major: number;
  vendor: string;
  arch: string;
  managed: boolean;
  compatible: boolean;
}

export interface Defaults {
  memoryMb: number;
  minMemoryMb: number;
  width: number;
  height: number;
  fullscreen: boolean;
  jvmArgs: string;
}

/** `microsoft` = Premium (licencia verificada) · `offline` = No Premium (cuenta local). */
export type AccountKind = "microsoft" | "offline";

export interface Account {
  id: string;
  name: string;
  skinUrl: string | null;
  kind: AccountKind;
}

export interface StoredAccount {
  id: string;
  name: string;
  kind: AccountKind;
  skinUrl: string | null;
  addedAt: string;
}

/**
 * verified: licencia comprobada en esta sesión · stored: token guardado, sin comprobar aún ·
 * signed-out: hay que volver a iniciar sesión · local: cuenta No Premium.
 */
export type AccountStatus = "verified" | "stored" | "signed-out" | "local";

export interface AccountView {
  id: string;
  name: string;
  kind: AccountKind;
  skinUrl: string | null;
  addedAt: string;
  active: boolean;
  status: AccountStatus;
}

export interface Capabilities {
  browse: boolean;
  install: boolean;
  download: boolean;
  manage: boolean;
  play: boolean;
  playBlockedReason: string | null;
}

export interface AccountsState {
  accounts: AccountView[];
  activeId: string | null;
  capabilities: Capabilities;
  clientIdConfigured: boolean;
  notice: string | null;
}

export interface DeviceCode {
  deviceCode: string;
  userCode: string;
  verificationUri: string;
  expiresIn: number;
  interval: number;
  message: string;
}

export interface GithubStatus {
  configured: boolean;
  connected: boolean;
  login: string | null;
  owner: string;
  repo: string;
  branch: string;
  catalogPath: string;
  catalogUrl: string | null;
  canPublish: boolean;
  message: string | null;
}

export interface IconUpload {
  fileName: string;
  dataBase64: string;
}

export interface PublishRequest {
  entry: CatalogEntry;
  icon: IconUpload | null;
}

export interface PublishResult {
  commitSha: string;
  commitUrl: string;
  files: string[];
  catalogUrl: string | null;
}

export interface HashResult {
  sha256: string;
  size: number;
  fileName: string;
}

export interface UpdateCheck {
  currentVersion: string;
  latestVersion: string;
  available: boolean;
  url: string;
  notes: string;
  publishedAt: string;
}

export interface InstalledVersion {
  id: string;
  size: number;
  installedAt: string;
}

export interface DownloadProgress {
  id: string;
  label: string;
  downloaded: number;
  total: number;
  percent: number;
  speedBps: number;
  status: string;
  error: string | null;
}

export interface InstallProgress {
  instanceId: string;
  stage: string;
  message: string;
  current: number;
  total: number;
  percent: number;
  done: boolean;
  error: string | null;
}

export interface InstanceEvent {
  instanceId: string;
  state: string;
  message: string;
  pid: number | null;
  exitCode: number | null;
}

export interface ModFile {
  name: string;
  relativePath: string;
  enabled: boolean;
  size: number;
  modifiedAt: string;
}

export interface PathsInfo {
  dataDir: string;
  gameDir: string;
  instancesDir: string;
  javaDir: string;
  cacheDir: string;
  logsDir: string;
}

export interface Bootstrap {
  appVersion: string;
  config: AppConfig;
  catalog: CatalogData;
  instances: InstanceView[];
  account: Account | null;
  accounts: AccountsState;
  paths: PathsInfo;
  defaults: Defaults;
}

export type PageId =
  | "inicio"
  | "biblioteca"
  | "explorar"
  | "descargas"
  | "administracion"
  | "ajustes"
  | "perfil";
