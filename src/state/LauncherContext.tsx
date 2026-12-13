import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { api, errorMessage, subscribe } from "../lib/api";
import type {
  Account,
  AccountsState,
  AppConfig,
  Bootstrap,
  CatalogData,
  DownloadProgress,
  InstallProgress,
  InstanceView,
  PathsInfo,
} from "../lib/types";

export type ToastKind = "info" | "success" | "error";

export interface Toast {
  id: number;
  kind: ToastKind;
  message: string;
}

interface LauncherValue {
  ready: boolean;
  fatal: string | null;
  appVersion: string;
  paths: PathsInfo | null;
  config: AppConfig | null;
  catalog: CatalogData | null;
  instances: InstanceView[];
  /** Cuenta activa (Premium o No Premium), tal y como la informa Rust. */
  account: Account | null;
  accounts: AccountsState | null;
  /** True si hay que mostrar la pantalla de elegir/crear cuenta (no hay ninguna guardada). */
  needsAccountSetup: boolean;
  downloads: Record<string, DownloadProgress>;
  installs: Record<string, InstallProgress>;
  running: Record<string, number>;
  logs: Record<string, string[]>;
  toasts: Toast[];
  activeInstance: InstanceView | null;
  notify: (message: string, kind?: ToastKind) => void;
  dismissToast: (id: number) => void;
  refreshInstances: () => Promise<void>;
  refreshCatalog: () => Promise<void>;
  applyConfig: (config: AppConfig) => void;
  setAccounts: (accounts: AccountsState) => void;
  skipAccountSetup: () => void;
  selectInstance: (id: string) => Promise<void>;
  play: (id: string) => Promise<void>;
  install: (id: string) => Promise<void>;
  stop: (id: string) => Promise<void>;
  clearInstall: (id: string) => void;
  clearDownloads: () => void;
}

const LauncherContext = createContext<LauncherValue | null>(null);

let toastSeq = 1;

export function LauncherProvider({ children }: { children: ReactNode }) {
  const [bootstrap, setBootstrap] = useState<Bootstrap | null>(null);
  const [fatal, setFatal] = useState<string | null>(null);
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [catalog, setCatalog] = useState<CatalogData | null>(null);
  const [instances, setInstances] = useState<InstanceView[]>([]);
  const [accounts, setAccountsState] = useState<AccountsState | null>(null);
  const [setupSkipped, setSetupSkipped] = useState(false);
  const [downloads, setDownloads] = useState<Record<string, DownloadProgress>>({});
  const [installs, setInstalls] = useState<Record<string, InstallProgress>>({});
  const [running, setRunning] = useState<Record<string, number>>({});
  const [logs, setLogs] = useState<Record<string, string[]>>({});
  const [toasts, setToasts] = useState<Toast[]>([]);
  const bootstrapRef = useRef<Bootstrap | null>(null);
  const notifiedInstalls = useRef<Set<string>>(new Set());

  const notify = useCallback((message: string, kind: ToastKind = "info") => {
    const id = toastSeq++;
    setToasts((current) => [...current.slice(-4), { id, kind, message }]);
    window.setTimeout(() => {
      setToasts((current) => current.filter((toast) => toast.id !== id));
    }, 6500);
  }, []);

  const dismissToast = useCallback((id: number) => {
    setToasts((current) => current.filter((toast) => toast.id !== id));
  }, []);

  const refreshInstances = useCallback(async () => {
    try {
      const list = await api.instances();
      setInstances(list);
    } catch (error) {
      notify(errorMessage(error), "error");
    }
  }, [notify]);

  const refreshCatalog = useCallback(async () => {
    try {
      const data = await api.catalogRefresh();
      setCatalog(data);
      if (data.warning) notify(data.warning, "info");
      else notify("Catálogo actualizado desde el repositorio remoto.", "success");
    } catch (error) {
      notify(errorMessage(error), "error");
      throw error;
    }
  }, [notify]);

  useEffect(() => {
    let disposed = false;
    api
      .bootstrap()
      .then((data) => {
        if (disposed) return;
        bootstrapRef.current = data;
        setBootstrap(data);
        setConfig(data.config);
        setCatalog(data.catalog);
        setInstances(data.instances);
        setAccountsState(data.accounts);
        if (data.config.catalogAutoRefresh) {
          api
            .catalogRefresh()
            .then((catalogData) => {
              if (!disposed) setCatalog(catalogData);
            })
            .catch(() => {
              /* el catálogo en caché/semilla sigue siendo válido */
            });
        }
        if (data.config.firstRun) {
          notify("Bienvenido a RustCraft. Revisa Java y la memoria RAM en Configuración.", "info");
        }
        if (data.accounts.notice) notify(data.accounts.notice, "info");
      })
      .catch((error) => setFatal(errorMessage(error)));
    return () => {
      disposed = true;
    };
  }, [notify]);

  useEffect(() => {
    let unsub: (() => void) | null = null;
    let disposed = false;
    subscribe({
      onDownload: (payload) => {
        setDownloads((current) => ({ ...current, [payload.id]: payload }));
      },
      onInstall: (payload) => {
        setInstalls((current) => ({ ...current, [payload.instanceId]: payload }));
        if (payload.done && !notifiedInstalls.current.has(payload.instanceId)) {
          notifiedInstalls.current.add(payload.instanceId);
          void refreshInstances();
          if (payload.error) notify(payload.error, "error");
          else notify("Instalación completada. Perfil listo para jugar.", "success");
        }
        if (!payload.done && payload.error) {
          notify(payload.error, "error");
        }
      },
      onLog: (payload) => {
        setLogs((current) => {
          const previous = current[payload.instanceId] ?? [];
          const next = [...previous, payload.line];
          if (next.length > 250) next.splice(0, next.length - 250);
          return { ...current, [payload.instanceId]: next };
        });
      },
      onInstance: (payload) => {
        if (payload.state === "running" && payload.pid) {
          setRunning((current) => ({ ...current, [payload.instanceId]: payload.pid as number }));
        }
        if (payload.state === "stopped") {
          setRunning((current) => {
            const next = { ...current };
            delete next[payload.instanceId];
            return next;
          });
          void refreshInstances();
          notify(
            payload.exitCode && payload.exitCode !== 0
              ? `Minecraft se cerró con código ${payload.exitCode}. Revisa el registro.`
              : "Minecraft se cerró.",
            payload.exitCode && payload.exitCode !== 0 ? "error" : "info",
          );
        }
      },
    })
      .then((unlisten) => {
        if (disposed) unlisten();
        else unsub = unlisten;
      })
      .catch((error) => notify(errorMessage(error), "error"));
    return () => {
      disposed = true;
      unsub?.();
    };
  }, [notify, refreshInstances]);

  const applyConfig = useCallback((next: AppConfig) => {
    setConfig(next);
  }, []);

  const setAccounts = useCallback((next: AccountsState) => {
    setAccountsState(next);
  }, []);

  const skipAccountSetup = useCallback(() => setSetupSkipped(true), []);

  const account = useMemo<Account | null>(() => {
    const active = accounts?.accounts.find((item) => item.id === accounts.activeId);
    if (!active) return null;
    return { id: active.id, name: active.name, skinUrl: active.skinUrl, kind: active.kind };
  }, [accounts]);

  const needsAccountSetup = accounts !== null && accounts.accounts.length === 0 && !setupSkipped;

  const selectInstance = useCallback(
    async (id: string) => {
      try {
        await api.setActiveInstance(id);
        setConfig((current) => (current ? { ...current, activeInstance: id } : current));
        setInstances((current) =>
          current.map((item) => ({ ...item })),
        );
        notify("Perfil activo actualizado.", "success");
      } catch (error) {
        notify(errorMessage(error), "error");
      }
    },
    [notify],
  );

  const play = useCallback(
    async (id: string) => {
      try {
        await api.setActiveInstance(id);
        const pid = await api.launchInstance(id);
        setRunning((current) => ({ ...current, [id]: pid }));
        notify(`Minecraft iniciado (PID ${pid}).`, "success");
        await refreshInstances();
      } catch (error) {
        notify(errorMessage(error), "error");
        throw error;
      }
    },
    [notify, refreshInstances],
  );

  const install = useCallback(
    async (id: string) => {
      notifiedInstalls.current.delete(id);
      try {
        await api.installInstance(id);
        await refreshInstances();
      } catch (error) {
        notify(errorMessage(error), "error");
        throw error;
      }
    },
    [notify, refreshInstances],
  );

  const stop = useCallback(
    async (id: string) => {
      try {
        await api.stopInstance(id);
        notify("Deteniendo Minecraft...", "info");
      } catch (error) {
        notify(errorMessage(error), "error");
      }
    },
    [notify],
  );

  const clearInstall = useCallback((id: string) => {
    setInstalls((current) => {
      const next = { ...current };
      delete next[id];
      return next;
    });
    setLogs((current) => {
      const next = { ...current };
      delete next[id];
      return next;
    });
  }, []);

  const clearDownloads = useCallback(() => {
    setDownloads({});
  }, []);

  const activeInstance = useMemo(() => {
    const activeId = config?.activeInstance ?? null;
    return instances.find((item) => item.id === activeId) ?? instances[0] ?? null;
  }, [config?.activeInstance, instances]);

  const value = useMemo<LauncherValue>(
    () => ({
      ready: bootstrap !== null,
      fatal,
      appVersion: bootstrap?.appVersion ?? "0.0.0",
      paths: bootstrap?.paths ?? null,
      config,
      catalog,
      instances,
      account,
      accounts,
      needsAccountSetup,
      downloads,
      installs,
      running,
      logs,
      toasts,
      activeInstance,
      notify,
      dismissToast,
      refreshInstances,
      refreshCatalog,
      applyConfig,
      setAccounts,
      skipAccountSetup,
      selectInstance,
      play,
      install,
      stop,
      clearInstall,
      clearDownloads,
    }),
    [
      bootstrap,
      fatal,
      config,
      catalog,
      instances,
      account,
      accounts,
      needsAccountSetup,
      downloads,
      installs,
      running,
      logs,
      toasts,
      activeInstance,
      notify,
      dismissToast,
      refreshInstances,
      refreshCatalog,
      applyConfig,
      setAccounts,
      skipAccountSetup,
      selectInstance,
      play,
      install,
      stop,
      clearInstall,
      clearDownloads,
    ],
  );

  return <LauncherContext.Provider value={value}>{children}</LauncherContext.Provider>;
}

export function useLauncher(): LauncherValue {
  const value = useContext(LauncherContext);
  if (!value) throw new Error("useLauncher debe usarse dentro de LauncherProvider");
  return value;
}
