import { useEffect, useState } from "react";
import {
  Check,
  Cpu,
  DownloadCloud,
  ExternalLink,
  FolderOpen,
  HardDrive,
  KeyRound,
  Loader2,
  RefreshCw,
  Save,
  Server,
  SlidersHorizontal,
  Trash2,
  Zap,
} from "lucide-react";
import {
  api,
  errorMessage,
  openExternal,
  pickDirectory,
  pickFile,
  revealFolder,
} from "../lib/api";
import type { AppConfig, InstalledVersion, JavaRuntime, UpdateCheck } from "../lib/types";
import { formatBytes, formatDate, formatDateTime } from "../lib/format";
import { useLauncher } from "../state/LauncherContext";
import { EmptyState } from "../components/EmptyState";

export function SettingsPage() {
  const { config, paths, appVersion, applyConfig, notify, refreshCatalog } = useLauncher();
  const [draft, setDraft] = useState<AppConfig | null>(config);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [javaList, setJavaList] = useState<JavaRuntime[]>([]);
  const [versions, setVersions] = useState<InstalledVersion[]>([]);
  const [update, setUpdate] = useState<UpdateCheck | null>(null);

  useEffect(() => {
    setDraft(config);
  }, [config]);

  useEffect(() => {
    void loadJava();
    void loadVersions();
  }, []);

  async function loadJava() {
    try {
      setJavaList(await api.javaDetect());
    } catch (err) {
      notify(errorMessage(err), "error");
    }
  }

  async function loadVersions() {
    try {
      setVersions(await api.installedVersions());
    } catch {
      setVersions([]);
    }
  }

  if (!draft) {
    return (
      <div className="page">
        <EmptyState icon={<SlidersHorizontal size={28} />} title="Cargando configuración" description="Espera un momento…" />
      </div>
    );
  }

  function patch(part: Partial<AppConfig>) {
    setDraft((current) => (current ? { ...current, ...part } : current));
  }

  function patchAuth(part: Partial<AppConfig["auth"]>) {
    setDraft((current) => (current ? { ...current, auth: { ...current.auth, ...part } } : current));
  }

  async function save() {
    if (!draft) return;
    setBusy("save");
    setError(null);
    try {
      const saved = await api.saveConfig(draft);
      applyConfig(saved);
      notify("Configuración guardada.", "success");
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(null);
    }
  }

  async function chooseGameDir() {
    const dir = await pickDirectory();
    if (dir) patch({ gameDir: dir });
  }

  async function chooseJava() {
    const file = await pickFile([{ name: "java.exe", extensions: ["exe"] }]);
    if (!file) return;
    setBusy("java-probe");
    try {
      const info = await api.javaProbe(file);
      patch({ javaPath: file, autoJava: false });
      setJavaList((current) => [info, ...current.filter((item) => item.path !== info.path)]);
      notify(`Java ${info.major} detectado (${info.vendor}).`, "success");
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(null);
    }
  }

  async function installJava(major: number) {
    setBusy(`java-${major}`);
    setError(null);
    try {
      const info = await api.javaInstall(major);
      patch({ javaPath: info.path, autoJava: false });
      await loadJava();
      notify(`Java ${major} instalado automáticamente.`, "success");
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(null);
    }
  }

  async function checkUpdates() {
    setBusy("updates");
    setError(null);
    setUpdate(null);
    try {
      const result = await api.updateCheck();
      setUpdate(result);
      notify(
        result.available
          ? `Nueva versión disponible: ${result.latestVersion}`
          : `Estás en la última versión (${result.currentVersion}).`,
        result.available ? "success" : "info",
      );
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(null);
    }
  }

  const derived = draft.github.owner && draft.github.repo
    ? `https://raw.githubusercontent.com/${draft.github.owner}/${draft.github.repo}/${draft.github.branch}/${draft.github.catalogPath}/index.json`
    : null;

  return (
    <div className="page settings-page">
      <div className="page-heading">
        <div>
          <p className="eyebrow">Configuración</p>
          <h1>Ajustes del launcher</h1>
          <p className="page-subtitle">
            Valores globales que se aplican a todos los perfiles. Las excepciones se configuran por perfil.
          </p>
        </div>
        <div className="heading-actions">
          <button type="button" className="primary-button" onClick={() => void save()} disabled={busy === "save"}>
            {busy === "save" ? <Loader2 size={16} className="spin" /> : <Save size={16} />}
            Guardar cambios
          </button>
        </div>
      </div>

      {error && <div className="inline-error">{error}</div>}

      <div className="settings-grid">
        <section className="panel">
          <header className="panel-header">
            <div>
              <h2>
                <Cpu size={18} /> Rendimiento
              </h2>
              <p>Memoria, resolución y argumentos de la JVM</p>
            </div>
          </header>
          <div className="form-grid">
            <label className="field">
              <span>Memoria máxima (MB)</span>
              <input
                type="number"
                min={512}
                max={65536}
                step={256}
                value={draft.memoryMb}
                onChange={(event) => patch({ memoryMb: Number(event.target.value) })}
              />
            </label>
            <label className="field">
              <span>Memoria inicial (MB)</span>
              <input
                type="number"
                min={256}
                max={draft.memoryMb}
                step={128}
                value={draft.minMemoryMb}
                onChange={(event) => patch({ minMemoryMb: Number(event.target.value) })}
              />
            </label>
            <label className="field">
              <span>Ancho de ventana</span>
              <input
                type="number"
                min={640}
                max={7680}
                value={draft.width}
                onChange={(event) => patch({ width: Number(event.target.value) })}
              />
            </label>
            <label className="field">
              <span>Alto de ventana</span>
              <input
                type="number"
                min={480}
                max={4320}
                value={draft.height}
                onChange={(event) => patch({ height: Number(event.target.value) })}
              />
            </label>
            <label className="field span-2">
              <span>Argumentos JVM globales</span>
              <input
                value={draft.jvmArgs}
                onChange={(event) => patch({ jvmArgs: event.target.value })}
                placeholder="-XX:+UseG1GC -XX:MaxGCPauseMillis=50"
              />
              <small className="field-hint">Se añaden después de los argumentos del loader. Vacío = ninguno.</small>
            </label>
            <label className="check">
              <input
                type="checkbox"
                checked={draft.fullscreen}
                onChange={(event) => patch({ fullscreen: event.target.checked })}
              />
              Pantalla completa por defecto
            </label>
            <label className="check">
              <input
                type="checkbox"
                checked={draft.closeOnLaunch}
                onChange={(event) => patch({ closeOnLaunch: event.target.checked })}
              />
              Cerrar el launcher al jugar
            </label>
          </div>
        </section>

        <section className="panel">
          <header className="panel-header">
            <div>
              <h2>
                <Zap size={18} /> Java
              </h2>
              <p>Detección automática y descarga de Temurin</p>
            </div>
          </header>
          <label className="check">
            <input
              type="checkbox"
              checked={draft.autoJava}
              onChange={(event) => patch({ autoJava: event.target.checked, javaPath: event.target.checked ? null : draft.javaPath })}
            />
            Elegir Java automáticamente según la versión de Minecraft
          </label>
          <div className="field">
            <span>Ruta de Java personalizada</span>
            <div className="inline-input">
              <input
                value={draft.javaPath ?? ""}
                onChange={(event) => patch({ javaPath: event.target.value || null })}
                placeholder="Automático"
              />
              <button type="button" className="secondary-button" onClick={() => void chooseJava()} disabled={busy === "java-probe"}>
                {busy === "java-probe" ? <Loader2 size={15} className="spin" /> : <FolderOpen size={15} />}
                Elegir
              </button>
            </div>
          </div>
          <div className="inline-actions">
            <button type="button" className="small-button" onClick={() => void installJava(8)} disabled={busy !== null}>
              {busy === "java-8" ? <Loader2 size={14} className="spin" /> : <DownloadCloud size={14} />} Instalar Java 8
            </button>
            <button type="button" className="small-button" onClick={() => void installJava(17)} disabled={busy !== null}>
              {busy === "java-17" ? <Loader2 size={14} className="spin" /> : <DownloadCloud size={14} />} Java 17
            </button>
            <button type="button" className="small-button" onClick={() => void installJava(21)} disabled={busy !== null}>
              {busy === "java-21" ? <Loader2 size={14} className="spin" /> : <DownloadCloud size={14} />} Java 21
            </button>
          </div>
          <ul className="runtime-list">
            {javaList.map((runtime) => (
              <li key={runtime.path}>
                <div>
                  <strong>
                    Java {runtime.major} · {runtime.vendor}
                  </strong>
                  <small>
                    {runtime.version} · {runtime.arch} {runtime.managed ? "· gestionado" : ""}
                  </small>
                  <small className="path-line">{runtime.path}</small>
                </div>
                <button
                  type="button"
                  className="small-button"
                  onClick={() => patch({ javaPath: runtime.path, autoJava: false })}
                >
                  Usar
                </button>
              </li>
            ))}
            {javaList.length === 0 && <li className="muted">No se detectaron instalaciones de Java.</li>}
          </ul>
        </section>

        <section className="panel">
          <header className="panel-header">
            <div>
              <h2>
                <HardDrive size={18} /> Rutas
              </h2>
              <p>Dónde se guardan instancias, Java y caché</p>
            </div>
          </header>
          <div className="field">
            <span>Directorio del juego</span>
            <div className="inline-input">
              <input
                value={draft.gameDir}
                onChange={(event) => patch({ gameDir: event.target.value })}
                placeholder="Predeterminado de la aplicación"
              />
              <button type="button" className="secondary-button" onClick={() => void chooseGameDir()}>
                <FolderOpen size={15} /> Elegir
              </button>
            </div>
          </div>
          <div className="path-grid">
            <div>
              <span>Datos</span>
              <code>{paths?.dataDir ?? "—"}</code>
            </div>
            <div>
              <span>Instancias</span>
              <code>{paths?.instancesDir ?? "—"}</code>
            </div>
            <div>
              <span>Java gestionado</span>
              <code>{paths?.javaDir ?? "—"}</code>
            </div>
            <div>
              <span>Caché</span>
              <code>{paths?.cacheDir ?? "—"}</code>
            </div>
          </div>
          {paths && (
            <button type="button" className="secondary-button" onClick={() => void revealFolder(paths.dataDir)}>
              <FolderOpen size={16} /> Abrir carpeta de datos
            </button>
          )}
        </section>

        <section className="panel">
          <header className="panel-header">
            <div>
              <h2>
                <DownloadCloud size={18} /> Descargas
              </h2>
              <p>Concurrencia y límite de velocidad</p>
            </div>
          </header>
          <div className="form-grid">
            <label className="field">
              <span>Descargas simultáneas</span>
              <input
                type="number"
                min={1}
                max={16}
                value={draft.downloadConcurrency}
                onChange={(event) => patch({ downloadConcurrency: Number(event.target.value) })}
              />
            </label>
            <label className="field">
              <span>Límite de velocidad (KiB/s)</span>
              <input
                type="number"
                min={0}
                max={2000000}
                step={128}
                value={draft.downloadLimitKbps}
                onChange={(event) => patch({ downloadLimitKbps: Number(event.target.value) })}
              />
              <small className="field-hint">0 = sin límite.</small>
            </label>
          </div>
        </section>

        <section className="panel">
          <header className="panel-header">
            <div>
              <h2>
                <Server size={18} /> Catálogo
              </h2>
              <p>Origen de modpacks publicado en GitHub</p>
            </div>
          </header>
          <div className="field">
            <span>URL de index.json</span>
            <input
              value={draft.catalogUrl}
              onChange={(event) => patch({ catalogUrl: event.target.value })}
              placeholder={derived ?? "https://raw.githubusercontent.com/usuario/repositorio/main/catalog/index.json"}
            />
            <small className="field-hint">
              Si se deja vacío se deriva de la configuración de GitHub en Administración.
            </small>
          </div>
          <div className="inline-actions">
            <label className="check">
              <input
                type="checkbox"
                checked={draft.catalogAutoRefresh}
                onChange={(event) => patch({ catalogAutoRefresh: event.target.checked })}
              />
              Actualizar al iniciar
            </label>
            <label className="check">
              <input
                type="checkbox"
                checked={draft.showSnapshots}
                onChange={(event) => patch({ showSnapshots: event.target.checked })}
              />
              Mostrar snapshots de Minecraft
            </label>
          </div>
          <button type="button" className="secondary-button" onClick={() => void refreshCatalog().catch(() => undefined)}>
            <RefreshCw size={16} /> Actualizar ahora
          </button>
          {draft.github.owner && (
            <div className="path-grid">
              <div>
                <span>Repositorio</span>
                <code>
                  {draft.github.owner}/{draft.github.repo} · {draft.github.branch}
                </code>
              </div>
              <div>
                <span>Carpeta</span>
                <code>{draft.github.catalogPath}</code>
              </div>
            </div>
          )}
        </section>

        <section className="panel">
          <header className="panel-header">
            <div>
              <h2>
                <RefreshCw size={18} /> Actualizaciones del launcher
              </h2>
              <p>Versión actual {appVersion}</p>
            </div>
          </header>
          <div className="field">
            <span>Repositorio de releases</span>
            <input
              value={draft.updatesRepo}
              onChange={(event) => patch({ updatesRepo: event.target.value })}
              placeholder="propietario/rustcraft-launcher"
            />
            <small className="field-hint">
              Se consulta la última release de GitHub. El aviso abre la página de descarga oficial.
            </small>
          </div>
          <button type="button" className="secondary-button" onClick={() => void checkUpdates()} disabled={busy === "updates"}>
            {busy === "updates" ? <Loader2 size={16} className="spin" /> : <RefreshCw size={16} />}
            Buscar actualizaciones
          </button>
          {update && (
            <div className={`update-result ${update.available ? "available" : ""}`}>
              <strong>
                {update.available
                  ? `Nueva versión ${update.latestVersion} disponible`
                  : `Sin actualizaciones (${update.latestVersion})`}
              </strong>
              <small>Publicada el {formatDateTime(update.publishedAt)}</small>
              {update.notes && <p>{update.notes}</p>}
              {update.available && update.url.startsWith("https://") && (
                <button type="button" className="small-button accent" onClick={() => void openExternal(update.url)}>
                  <ExternalLink size={14} /> Abrir descarga oficial
                </button>
              )}
            </div>
          )}
        </section>

        <section className="panel">
          <header className="panel-header">
            <div>
              <h2>
                <KeyRound size={18} /> Cuenta Microsoft
              </h2>
              <p>Autenticación oficial sin credenciales incrustadas</p>
            </div>
          </header>
          <div className="field">
            <span>Application (client) ID de Microsoft Entra</span>
            <input
              value={draft.auth.clientId}
              onChange={(event) => patchAuth({ clientId: event.target.value })}
              placeholder="00000000-0000-0000-0000-000000000000"
            />
            <small className="field-hint">
              Crea una app pública en Microsoft Entra con “Allow public client flows”. Consulta docs/AUTH.md.
            </small>
          </div>
          <div className="field">
            <span>Tenant</span>
            <select value={draft.auth.tenant} onChange={(event) => patchAuth({ tenant: event.target.value })}>
              <option value="consumers">consumers (cuentas personales)</option>
              <option value="organizations">organizations (trabajo o escuela)</option>
              <option value="common">common (ambas)</option>
            </select>
            <small className="field-hint">Para tenants concretos también puedes indicar su ID.</small>
          </div>
        </section>

        <section className="panel">
          <header className="panel-header">
            <div>
              <h2>
                <HardDrive size={18} /> Versiones instaladas
              </h2>
              <p>Metadatos presentes en la carpeta compartida de Minecraft</p>
            </div>
            <button type="button" className="ghost-button" onClick={() => void loadVersions()}>
              <RefreshCw size={14} /> Refrescar
            </button>
          </header>
          {versions.length === 0 ? (
            <p className="muted">Aún no hay versiones instaladas.</p>
          ) : (
            <ul className="version-list">
              {versions.map((version) => (
                <li key={version.id}>
                  <div>
                    <strong>{version.id}</strong>
                    <small>{formatDate(version.installedAt)}</small>
                  </div>
                  <span className="badge badge-muted">{formatBytes(version.size)}</span>
                </li>
              ))}
            </ul>
          )}
        </section>
      </div>

      <div className="sticky-save">
        <span><Check size={15} /> Los cambios se aplican a los perfiles que no tengan valores propios.</span>
        <button type="button" className="primary-button" onClick={() => void save()} disabled={busy === "save"}>
          {busy === "save" ? <Loader2 size={16} className="spin" /> : <Save size={16} />}
          Guardar configuración
        </button>
      </div>

      <p className="muted small">
        <Trash2 size={13} /> RustCraft no guarda contraseñas. El token de GitHub vive en el Administrador de
        credenciales de Windows y la sesión de cada cuenta Microsoft se renueva con su propio refresh token protegido por el sistema. Las cuentas No Premium se gestionan en Perfil.
      </p>
    </div>
  );
}
