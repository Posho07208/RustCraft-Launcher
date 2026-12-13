import { useEffect, useMemo, useState } from "react";
import {
  Box,
  Check,
  Copy,
  Download,
  FileArchive,
  FolderOpen,
  Loader2,
  Package,
  Pencil,
  Play,
  Plus,
  RefreshCw,
  Search,
  Square,
  Trash2,
  Upload,
  Wrench,
} from "lucide-react";
import { api, errorMessage, pickFile, pickSavePath, revealFolder } from "../lib/api";
import type {
  InstanceView,
  JavaRuntime,
  LoaderKind,
  MinecraftVersion,
  ModFile,
  PageId,
} from "../lib/types";
import { formatBytes, formatDuration, loaderLabel, relativeTime, stateLabel } from "../lib/format";
import { useLauncher } from "../state/LauncherContext";
import { Modal } from "../components/Modal";
import { ProgressBar } from "../components/ProgressBar";
import { EmptyState } from "../components/EmptyState";

export function LibraryPage({ onNavigate }: { onNavigate: (page: PageId) => void }) {
  const {
    instances,
    config,
    account,
    accounts,
    installs,
    running,
    install,
    play,
    stop,
    selectInstance,
    activeInstance,
    notify,
    refreshInstances,
  } = useLauncher();
  const [query, setQuery] = useState("");
  const [createOpen, setCreateOpen] = useState(false);
  const [importOpen, setImportOpen] = useState(false);
  const [editTarget, setEditTarget] = useState<InstanceView | null>(null);
  const [modsTarget, setModsTarget] = useState<InstanceView | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<InstanceView | null>(null);
  const [exportTarget, setExportTarget] = useState<InstanceView | null>(null);
  const [busy, setBusy] = useState<string | null>(null);

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!needle) return instances;
    return instances.filter(
      (item) =>
        item.name.toLowerCase().includes(needle) ||
        item.mcVersion.includes(needle) ||
        item.loader.includes(needle),
    );
  }, [instances, query]);

  async function handlePlay(instance: InstanceView) {
    if (!running[instance.id] && !account) {
      notify(accounts?.capabilities.playBlockedReason ?? "Selecciona o crea una cuenta en Perfil para jugar.", "error");
      onNavigate("perfil");
      return;
    }
    setBusy(`play-${instance.id}`);
    try {
      if (running[instance.id]) {
        await stop(instance.id);
      } else if (instance.state !== "ready") {
        await install(instance.id);
        await play(instance.id);
      } else {
        await play(instance.id);
      }
    } catch {
      /* el contexto informa del error */
    } finally {
      setBusy(null);
    }
  }

  async function handleInstall(instance: InstanceView) {
    setBusy(`install-${instance.id}`);
    try {
      await install(instance.id);
    } catch {
      /* el contexto informa del error */
    } finally {
      setBusy(null);
    }
  }

  async function handleUpdate(instance: InstanceView) {
    setBusy(`update-${instance.id}`);
    try {
      await api.updateInstance(instance.id);
      notify("Modpack actualizado correctamente.", "success");
      await refreshInstances();
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setBusy(null);
    }
  }

  async function handleDuplicate(instance: InstanceView) {
    setBusy(`dup-${instance.id}`);
    try {
      await api.duplicateInstance(instance.id, null);
      notify("Perfil duplicado. Los mundos no se copian.", "success");
      await refreshInstances();
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setBusy(null);
    }
  }

  async function handleDelete(instance: InstanceView) {
    setBusy(`del-${instance.id}`);
    try {
      await api.deleteInstance(instance.id);
      notify("Perfil eliminado.", "success");
      setDeleteTarget(null);
      await refreshInstances();
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setBusy(null);
    }
  }

  return (
    <div className="page">
      <div className="page-heading">
        <div>
          <p className="eyebrow">Biblioteca</p>
          <h1>Tus perfiles</h1>
          <p className="page-subtitle">
            Cada perfil tiene su propio directorio de juego: mods, configuraciones, mundos y recursos no se mezclan.
          </p>
        </div>
        <div className="heading-actions">
          <button type="button" className="secondary-button" onClick={() => setImportOpen(true)}>
            <Upload size={16} /> Importar
          </button>
          <button type="button" className="primary-button" onClick={() => setCreateOpen(true)}>
            <Plus size={17} /> Nuevo perfil
          </button>
        </div>
      </div>

      <div className="toolbar">
        <div className="search-field">
          <Search size={16} />
          <input
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="Buscar por nombre, versión o loader…"
          />
        </div>
        <span className="toolbar-count">{filtered.length} perfiles</span>
      </div>

      {instances.length === 0 ? (
        <EmptyState
          icon={<Box size={30} />}
          title="Tu biblioteca está vacía"
          description="Instala un perfil desde el catálogo o crea uno manual eligiendo la versión de Minecraft y el loader."
          action={
            <div className="inline-actions">
              <button type="button" className="primary-button" onClick={() => onNavigate("explorar")}>
                Explorar catálogo
              </button>
              <button type="button" className="secondary-button" onClick={() => setCreateOpen(true)}>
                Crear manualmente
              </button>
            </div>
          }
        />
      ) : (
        <div className="library-grid">
          {filtered.map((instance) => {
            const installState = installs[instance.id];
            const isInstalling = Boolean(installState && !installState.done);
            const isRunning = running[instance.id] !== undefined;
            const isActive = activeInstance?.id === instance.id;
            return (
              <article key={instance.id} className={`library-card ${isActive ? "active-profile" : ""}`}>
                <div className="library-art">
                  {instance.icon ? <img src={instance.icon} alt="" /> : <Package size={34} />}
                  {isActive && <span className="pill-active">Activo</span>}
                </div>
                <div className="library-body">
                  <div className="library-title">
                    <h3>{instance.name}</h3>
                    <span className={`badge state-${instance.state}`}>{stateLabel(instance.state)}</span>
                  </div>
                  <p className="library-desc">{instance.description || "Sin descripción."}</p>
                  <div className="tag-row">
                    <span className="badge">{instance.mcVersion}</span>
                    <span className="badge">{loaderLabel(instance.loader)}</span>
                    {instance.loaderVersion && <span className="badge badge-muted">{instance.loaderVersion}</span>}
                    <span className="badge badge-muted">v{instance.version}</span>
                  </div>

                  {isInstalling && installState && (
                    <div className="mini-progress">
                      <div>
                        <span>{installState.message}</span>
                        <strong>{Math.round(installState.percent)}%</strong>
                      </div>
                      <ProgressBar percent={installState.percent} />
                    </div>
                  )}

                  {instance.state === "error" && instance.lastError && (
                    <p className="mini-error">{instance.lastError}</p>
                  )}

                  <div className="library-stats">
                    <span>{formatBytes(instance.sizeBytes)}</span>
                    <span>{instance.modsCount} mods</span>
                    <span>{formatDuration(instance.playTimeSeconds)}</span>
                    <span title="Última sesión">{relativeTime(instance.lastPlayedAt)}</span>
                  </div>

                  {instance.update && (
                    <button
                      type="button"
                      className="update-banner"
                      onClick={() => void handleUpdate(instance)}
                      disabled={busy === `update-${instance.id}` || isInstalling}
                    >
                      <RefreshCw size={14} className={busy === `update-${instance.id}` ? "spin" : ""} />
                      Actualizar a {instance.update.latestVersion} · MC {instance.update.latestMc}
                    </button>
                  )}

                  <div className="library-actions">
                    <button
                      type="button"
                      className={`play-button compact ${isRunning ? "danger" : ""}`}
                      onClick={() => void handlePlay(instance)}
                      disabled={busy === `play-${instance.id}` || isInstalling}
                    >
                      {busy === `play-${instance.id}` ? (
                        <Loader2 size={16} className="spin" />
                      ) : isRunning ? (
                        <Square size={14} />
                      ) : (
                        <Play size={16} fill="currentColor" />
                      )}
                      {isRunning ? "Detener" : instance.state === "ready" ? "Jugar" : "Instalar y jugar"}
                    </button>
                    {instance.state !== "ready" && (
                      <button
                        type="button"
                        className="icon-button"
                        title="Instalar / reparar"
                        onClick={() => void handleInstall(instance)}
                        disabled={busy === `install-${instance.id}` || isInstalling}
                      >
                        {busy === `install-${instance.id}` ? (
                          <Loader2 size={16} className="spin" />
                        ) : (
                          <Download size={16} />
                        )}
                      </button>
                    )}
                    <button
                      type="button"
                      className="icon-button"
                      title="Mods"
                      onClick={() => setModsTarget(instance)}
                    >
                      <Wrench size={16} />
                    </button>
                    <button
                      type="button"
                      className="icon-button"
                      title="Editar"
                      onClick={() => setEditTarget(instance)}
                    >
                      <Pencil size={16} />
                    </button>
                    <button
                      type="button"
                      className="icon-button"
                      title="Duplicar"
                      onClick={() => void handleDuplicate(instance)}
                      disabled={busy === `dup-${instance.id}`}
                    >
                      <Copy size={16} />
                    </button>
                    <button
                      type="button"
                      className="icon-button"
                      title="Exportar"
                      onClick={() => setExportTarget(instance)}
                    >
                      <FileArchive size={16} />
                    </button>
                    <button
                      type="button"
                      className="icon-button"
                      title="Abrir carpeta"
                      onClick={() => void revealFolder(instance.instanceDir)}
                    >
                      <FolderOpen size={16} />
                    </button>
                    <button
                      type="button"
                      className="icon-button danger"
                      title="Eliminar"
                      onClick={() => setDeleteTarget(instance)}
                    >
                      <Trash2 size={16} />
                    </button>
                  </div>

                  {!isActive && (
                    <button
                      type="button"
                      className="link-button"
                      onClick={() => void selectInstance(instance.id)}
                    >
                      <Check size={14} /> Marcar como activo
                    </button>
                  )}
                </div>
              </article>
            );
          })}
        </div>
      )}

      <CreateModal
        open={createOpen}
        onClose={() => setCreateOpen(false)}
        onCreated={async (created, installNow) => {
          setCreateOpen(false);
          await refreshInstances();
          if (installNow) {
            void api.installInstance(created.id).catch((error) => notify(errorMessage(error), "error"));
          }
          notify(`Perfil “${created.name}” creado.`, "success");
        }}
      />
      <ImportModal
        open={importOpen}
        onClose={() => setImportOpen(false)}
        onCreated={async (created, installNow) => {
          setImportOpen(false);
          await refreshInstances();
          if (installNow) {
            void api.installInstance(created.id).catch((error) => notify(errorMessage(error), "error"));
          }
          notify(`Perfil “${created.name}” importado.`, "success");
        }}
      />
      {editTarget && (
        <EditModal
          instance={editTarget}
          defaultMemory={config?.memoryMb ?? 4096}
          onClose={() => setEditTarget(null)}
          onSaved={async () => {
            setEditTarget(null);
            await refreshInstances();
          }}
        />
      )}
      {modsTarget && <ModsModal instance={modsTarget} onClose={() => setModsTarget(null)} />}
      {exportTarget && (
        <ExportModal
          instance={exportTarget}
          onClose={() => setExportTarget(null)}
          onDone={() => setExportTarget(null)}
        />
      )}
      <Modal
        open={deleteTarget !== null}
        title="Eliminar perfil"
        subtitle={deleteTarget?.name}
        onClose={() => setDeleteTarget(null)}
        footer={
          <>
            <button type="button" className="secondary-button" onClick={() => setDeleteTarget(null)}>
              Cancelar
            </button>
            <button
              type="button"
              className="danger-button"
              disabled={busy?.startsWith("del-")}
              onClick={() => deleteTarget && void handleDelete(deleteTarget)}
            >
              {busy?.startsWith("del-") ? <Loader2 size={16} className="spin" /> : <Trash2 size={16} />}
              Eliminar definitivamente
            </button>
          </>
        }
      >
        <p className="modal-text">
          Se eliminará el perfil, sus mods, configuraciones y el enlace a sus mundos. Los archivos de mundo
          dentro del perfil se borrarán con la carpeta. Esta acción no se puede deshacer.
        </p>
        <p className="modal-path">{deleteTarget?.instanceDir}</p>
      </Modal>
    </div>
  );
}

const LOADERS: { value: LoaderKind; label: string }[] = [
  { value: "vanilla", label: "Vanilla" },
  { value: "fabric", label: "Fabric" },
  { value: "neoforge", label: "NeoForge" },
  { value: "forge", label: "Forge" },
  { value: "quilt", label: "Quilt" },
];

function CreateModal({
  open,
  onClose,
  onCreated,
}: {
  open: boolean;
  onClose: () => void;
  onCreated: (instance: InstanceView, installNow: boolean) => Promise<void>;
}) {
  const [name, setName] = useState("Mi perfil");
  const [description, setDescription] = useState("");
  const [mcVersion, setMcVersion] = useState("1.21.1");
  const [loader, setLoader] = useState<LoaderKind>("vanilla");
  const [loaderVersion, setLoaderVersion] = useState("");
  const [memoryMb, setMemoryMb] = useState(4096);
  const [installNow, setInstallNow] = useState(true);
  const [versions, setVersions] = useState<MinecraftVersion[]>([]);
  const [loadingVersions, setLoadingVersions] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setLoadingVersions(true);
    api
      .minecraftVersions(false)
      .then((list) => {
        setVersions(list);
        if (list.length > 0 && !list.some((item) => item.id === mcVersion)) setMcVersion(list[0].id);
      })
      .catch((err) => setError(errorMessage(err)))
      .finally(() => setLoadingVersions(false));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  async function submit() {
    setBusy(true);
    setError(null);
    try {
      const created = await api.createInstance({
        name: name.trim(),
        description: description.trim(),
        mcVersion,
        loader,
        loaderVersion: loaderVersion.trim() ? loaderVersion.trim() : null,
        icon: null,
        memoryMb,
      });
      await onCreated(created, installNow);
      setName("Mi perfil");
      setDescription("");
      setLoaderVersion("");
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Modal
      open={open}
      title="Nuevo perfil"
      subtitle="Elige la versión de Minecraft y el loader. La descarga se inicia al terminar."
      onClose={onClose}
      footer={
        <>
          <button type="button" className="secondary-button" onClick={onClose}>
            Cancelar
          </button>
          <button type="button" className="primary-button" onClick={() => void submit()} disabled={busy}>
            {busy ? <Loader2 size={16} className="spin" /> : <Plus size={16} />}
            Crear perfil
          </button>
        </>
      }
    >
      {error && <div className="inline-error">{error}</div>}
      <div className="form-grid">
        <label className="field span-2">
          <span>Nombre</span>
          <input value={name} onChange={(event) => setName(event.target.value)} maxLength={120} />
        </label>
        <label className="field span-2">
          <span>Descripción</span>
          <textarea
            value={description}
            onChange={(event) => setDescription(event.target.value)}
            rows={2}
            placeholder="Opcional"
          />
        </label>
        <label className="field">
          <span>Versión de Minecraft</span>
          <select value={mcVersion} onChange={(event) => setMcVersion(event.target.value)}>
            {versions.map((version) => (
              <option key={version.id} value={version.id}>
                {version.id} {version.kind !== "release" ? `(${version.kind})` : ""}
              </option>
            ))}
            {versions.length === 0 && <option value={mcVersion}>{mcVersion}</option>}
          </select>
          <small className="field-hint">Solo versiones estables; activa snapshots en Configuración.</small>
        </label>
        <label className="field">
          <span>Loader</span>
          <select value={loader} onChange={(event) => setLoader(event.target.value as LoaderKind)}>
            {LOADERS.map((item) => (
              <option key={item.value} value={item.value}>
                {item.label}
              </option>
            ))}
          </select>
        </label>
        {loader !== "vanilla" && (
          <label className="field span-2">
            <span>Versión del loader</span>
            <input
              value={loaderVersion}
              onChange={(event) => setLoaderVersion(event.target.value)}
              placeholder="Vacío = última estable recomendada"
            />
            <small className="field-hint">Si se deja vacío se consulta la última versión estable del loader.</small>
          </label>
        )}
        <label className="field span-2">
          <span>Memoria asignada (MB)</span>
          <input
            type="number"
            min={512}
            max={65536}
            step={256}
            value={memoryMb}
            onChange={(event) => setMemoryMb(Number(event.target.value))}
          />
        </label>
        <label className="check span-2">
          <input
            type="checkbox"
            checked={installNow}
            onChange={(event) => setInstallNow(event.target.checked)}
          />
          Instalar Minecraft y el loader al crear
        </label>
      </div>
      {loadingVersions && <p className="muted">Consultando versiones de Mojang…</p>}
    </Modal>
  );
}

function ImportModal({
  open,
  onClose,
  onCreated,
}: {
  open: boolean;
  onClose: () => void;
  onCreated: (instance: InstanceView, installNow: boolean) => Promise<void>;
}) {
  const [sourcePath, setSourcePath] = useState("");
  const [name, setName] = useState("");
  const [mcVersion, setMcVersion] = useState("");
  const [loader, setLoader] = useState<LoaderKind>("vanilla");
  const [loaderVersion, setLoaderVersion] = useState("");
  const [installNow, setInstallNow] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function chooseFile() {
    const selected = await pickFile([
      { name: "Modpacks", extensions: ["mrpack", "zip"] },
      { name: "Todos", extensions: ["*"] },
    ]);
    if (selected) setSourcePath(selected);
  }

  async function submit() {
    setBusy(true);
    setError(null);
    try {
      const created = await api.importInstance({
        sourcePath,
        name: name.trim() ? name.trim() : null,
        description: null,
        author: null,
        version: null,
        mcVersion: mcVersion.trim() ? mcVersion.trim() : null,
        loader,
        loaderVersion: loaderVersion.trim() ? loaderVersion.trim() : null,
      });
      await onCreated(created, installNow);
      setSourcePath("");
      setName("");
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Modal
      open={open}
      title="Importar modpack"
      subtitle="Archivos .mrpack de Modrinth o ZIP con carpeta de juego."
      onClose={onClose}
      footer={
        <>
          <button type="button" className="secondary-button" onClick={onClose}>
            Cancelar
          </button>
          <button
            type="button"
            className="primary-button"
            onClick={() => void submit()}
            disabled={busy || !sourcePath}
          >
            {busy ? <Loader2 size={16} className="spin" /> : <Upload size={16} />}
            Importar
          </button>
        </>
      }
    >
      {error && <div className="inline-error">{error}</div>}
      <div className="file-picker">
        <FileArchive size={22} />
        <div>
          <strong>{sourcePath ? sourcePath.split(/[\\/]/).pop() : "Selecciona un archivo"}</strong>
          <small>{sourcePath || "Formatos admitidos: .mrpack y .zip"}</small>
        </div>
        <button type="button" className="secondary-button" onClick={() => void chooseFile()}>
          Elegir…
        </button>
      </div>
      <div className="form-grid">
        <label className="field">
          <span>Nombre (opcional)</span>
          <input value={name} onChange={(event) => setName(event.target.value)} placeholder="Se detecta del modpack" />
        </label>
        <label className="field">
          <span>Versión de Minecraft</span>
          <input
            value={mcVersion}
            onChange={(event) => setMcVersion(event.target.value)}
            placeholder="Se detecta o usa 1.21.1"
          />
        </label>
        <label className="field">
          <span>Loader</span>
          <select value={loader} onChange={(event) => setLoader(event.target.value as LoaderKind)}>
            {LOADERS.map((item) => (
              <option key={item.value} value={item.value}>
                {item.label}
              </option>
            ))}
          </select>
        </label>
        <label className="field">
          <span>Versión del loader</span>
          <input
            value={loaderVersion}
            onChange={(event) => setLoaderVersion(event.target.value)}
            placeholder="Opcional"
          />
        </label>
        <label className="check span-2">
          <input
            type="checkbox"
            checked={installNow}
            onChange={(event) => setInstallNow(event.target.checked)}
          />
          Instalar Minecraft, loader y archivos del modpack al importar
        </label>
      </div>
    </Modal>
  );
}

function EditModal({
  instance,
  defaultMemory,
  onClose,
  onSaved,
}: {
  instance: InstanceView;
  defaultMemory: number;
  onClose: () => void;
  onSaved: () => Promise<void>;
}) {
  const { notify } = useLauncher();
  const [name, setName] = useState(instance.name);
  const [description, setDescription] = useState(instance.description);
  const [author, setAuthor] = useState(instance.author);
  const [version, setVersion] = useState(instance.version);
  const [memoryMb, setMemoryMb] = useState(instance.overrides.memoryMb ?? defaultMemory);
  const [javaPath, setJavaPath] = useState(instance.overrides.javaPath ?? "");
  const [jvmArgs, setJvmArgs] = useState(instance.overrides.jvmArgs ?? "");
  const [width, setWidth] = useState(instance.overrides.width ?? 0);
  const [height, setHeight] = useState(instance.overrides.height ?? 0);
  const [fullscreen, setFullscreen] = useState(instance.overrides.fullscreen ?? false);
  const [javaList, setJavaList] = useState<JavaRuntime[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api.javaDetect().then(setJavaList).catch(() => setJavaList([]));
  }, []);

  async function save() {
    setBusy(true);
    setError(null);
    try {
      await api.updateMetadata(instance.id, {
        name,
        description,
        author,
        version,
        memoryMb,
        javaPath: javaPath.trim() ? javaPath.trim() : "",
        jvmArgs,
        width: width > 0 ? width : null,
        height: height > 0 ? height : null,
        fullscreen,
      });
      notify("Perfil actualizado.", "success");
      await onSaved();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Modal
      open
      wide
      title="Editar perfil"
      subtitle={`${instance.mcVersion} · ${loaderLabel(instance.loader)}`}
      onClose={onClose}
      footer={
        <>
          <button type="button" className="secondary-button" onClick={onClose}>
            Cancelar
          </button>
          <button type="button" className="primary-button" onClick={() => void save()} disabled={busy}>
            {busy ? <Loader2 size={16} className="spin" /> : <Check size={16} />}
            Guardar cambios
          </button>
        </>
      }
    >
      {error && <div className="inline-error">{error}</div>}
      <div className="form-grid">
        <label className="field">
          <span>Nombre</span>
          <input value={name} onChange={(event) => setName(event.target.value)} />
        </label>
        <label className="field">
          <span>Autor</span>
          <input value={author} onChange={(event) => setAuthor(event.target.value)} />
        </label>
        <label className="field span-2">
          <span>Descripción</span>
          <textarea value={description} onChange={(event) => setDescription(event.target.value)} rows={3} />
        </label>
        <label className="field">
          <span>Versión del perfil</span>
          <input value={version} onChange={(event) => setVersion(event.target.value)} />
        </label>
        <label className="field">
          <span>Memoria (MB)</span>
          <input
            type="number"
            min={512}
            max={65536}
            step={256}
            value={memoryMb}
            onChange={(event) => setMemoryMb(Number(event.target.value))}
          />
        </label>
        <label className="field span-2">
          <span>Java del perfil</span>
          <select value={javaPath} onChange={(event) => setJavaPath(event.target.value)}>
            <option value="">Automático (según la versión)</option>
            {javaList.map((runtime) => (
              <option key={runtime.path} value={runtime.path}>
                Java {runtime.major} · {runtime.vendor} · {runtime.arch}
              </option>
            ))}
          </select>
        </label>
        <label className="field span-2">
          <span>Argumentos JVM del perfil</span>
          <input
            value={jvmArgs}
            onChange={(event) => setJvmArgs(event.target.value)}
            placeholder="Opcional; reemplaza los globales"
          />
        </label>
        <label className="field">
          <span>Ancho</span>
          <input
            type="number"
            min={0}
            max={7680}
            value={width}
            onChange={(event) => setWidth(Number(event.target.value))}
          />
        </label>
        <label className="field">
          <span>Alto</span>
          <input
            type="number"
            min={0}
            max={4320}
            value={height}
            onChange={(event) => setHeight(Number(event.target.value))}
          />
        </label>
        <label className="check span-2">
          <input
            type="checkbox"
            checked={fullscreen}
            onChange={(event) => setFullscreen(event.target.checked)}
          />
          Pantalla completa al iniciar
        </label>
      </div>
    </Modal>
  );
}

function ModsModal({ instance, onClose }: { instance: InstanceView; onClose: () => void }) {
  const { notify } = useLauncher();
  const [mods, setMods] = useState<ModFile[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);

  useEffect(() => {
    api
      .mods(instance.id)
      .then(setMods)
      .catch((err) => setError(errorMessage(err)))
      .finally(() => setLoading(false));
  }, [instance.id]);

  async function addMod() {
    const selected = await pickFile([{ name: "Mods", extensions: ["jar", "jar.disabled"] }]);
    if (!selected) return;
    setBusy("add");
    try {
      setMods(await api.addMod(instance.id, selected));
      notify("Mod añadido.", "success");
    } catch (err) {
      notify(errorMessage(err), "error");
    } finally {
      setBusy(null);
    }
  }

  async function toggle(mod: ModFile) {
    setBusy(mod.relativePath);
    try {
      setMods(await api.toggleMod(instance.id, mod.relativePath, !mod.enabled));
    } catch (err) {
      notify(errorMessage(err), "error");
    } finally {
      setBusy(null);
    }
  }

  async function remove(mod: ModFile) {
    setBusy(mod.relativePath);
    try {
      setMods(await api.deleteMod(instance.id, mod.relativePath));
      notify("Mod eliminado.", "success");
    } catch (err) {
      notify(errorMessage(err), "error");
    } finally {
      setBusy(null);
    }
  }

  return (
    <Modal
      open
      wide
      title="Mods del perfil"
      subtitle={`${instance.name} · ${mods.length} archivos`}
      onClose={onClose}
      footer={
        <>
          <button type="button" className="secondary-button" onClick={() => void addMod()} disabled={busy === "add"}>
            {busy === "add" ? <Loader2 size={16} className="spin" /> : <Plus size={16} />}
            Añadir mod .jar
          </button>
          <button type="button" className="primary-button" onClick={onClose}>
            Cerrar
          </button>
        </>
      }
    >
      {error && <div className="inline-error">{error}</div>}
      {loading ? (
        <p className="muted">Cargando mods…</p>
      ) : mods.length === 0 ? (
        <p className="muted">No hay mods en este perfil. Añade archivos .jar o instala un modpack.</p>
      ) : (
        <ul className="mod-list">
          {mods.map((mod) => (
            <li key={mod.relativePath} className={mod.enabled ? "" : "disabled"}>
              <div className="mod-main">
                <Package size={16} />
                <div>
                  <strong>{mod.name}</strong>
                  <small>
                    {formatBytes(mod.size)} · {relativeTime(mod.modifiedAt)}
                  </small>
                </div>
              </div>
              <div className="mod-actions">
                <label className="switch">
                  <input
                    type="checkbox"
                    checked={mod.enabled}
                    disabled={busy === mod.relativePath}
                    onChange={() => void toggle(mod)}
                  />
                  <span />
                </label>
                <button
                  type="button"
                  className="icon-button danger"
                  title="Eliminar"
                  onClick={() => void remove(mod)}
                  disabled={busy === mod.relativePath}
                >
                  <Trash2 size={15} />
                </button>
              </div>
            </li>
          ))}
        </ul>
      )}
    </Modal>
  );
}

function ExportModal({
  instance,
  onClose,
  onDone,
}: {
  instance: InstanceView;
  onClose: () => void;
  onDone: () => void;
}) {
  const { notify } = useLauncher();
  const [format, setFormat] = useState<"mrpack" | "zip">("mrpack");
  const [destination, setDestination] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function chooseDestination() {
    const ext = format === "mrpack" ? "mrpack" : "zip";
    const path = await pickSavePath(`${instance.name}.${ext}`, [
      { name: format === "mrpack" ? "Modrinth Modpack" : "Archivo ZIP", extensions: [ext] },
    ]);
    if (path) setDestination(path);
  }

  async function run() {
    setBusy(true);
    setError(null);
    try {
      const saved = await api.exportInstance(instance.id, format, destination);
      notify(`Exportado a ${saved}`, "success");
      onDone();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Modal
      open
      title="Exportar perfil"
      subtitle={instance.name}
      onClose={onClose}
      footer={
        <>
          <button type="button" className="secondary-button" onClick={onClose}>
            Cancelar
          </button>
          <button
            type="button"
            className="primary-button"
            disabled={busy || !destination}
            onClick={() => void run()}
          >
            {busy ? <Loader2 size={16} className="spin" /> : <FileArchive size={16} />}
            Exportar
          </button>
        </>
      }
    >
      {error && <div className="inline-error">{error}</div>}
      <div className="form-grid">
        <label className="field span-2">
          <span>Formato</span>
          <select value={format} onChange={(event) => setFormat(event.target.value as "mrpack" | "zip")}>
            <option value="mrpack">Modrinth .mrpack (portable a otros launchers)</option>
            <option value="zip">ZIP de RustCraft (conserva instance.json)</option>
          </select>
        </label>
        <div className="field span-2">
          <span>Destino</span>
          <div className="file-picker">
            <FileArchive size={18} />
            <div>
              <strong>{destination ? destination.split(/[\\/]/).pop() : "Sin destino"}</strong>
              <small>{destination || "Elige dónde guardar el archivo"}</small>
            </div>
            <button type="button" className="secondary-button" onClick={() => void chooseDestination()}>
              Elegir…
            </button>
          </div>
        </div>
      </div>
      <p className="muted small">
        Los mundos, logs, capturas y copias de seguridad se excluyen del paquete exportado. Las configuraciones y
        mods sí se incluyen como overrides.
      </p>
    </Modal>
  );
}
