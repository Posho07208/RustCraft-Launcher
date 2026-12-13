import { useEffect, useMemo, useState } from "react";
import {
  ArrowDown,
  ArrowUp,
  Check,
  ExternalLink,
  FileArchive,
  Github,
  ImagePlus,
  KeyRound,
  Loader2,
  Plus,
  RefreshCw,
  Rocket,
  ShieldCheck,
  Trash2,
  Unlink,
  Upload,
} from "lucide-react";
import {
  api,
  errorMessage,
  openExternal,
  pickFile,
} from "../lib/api";
import type {
  CatalogEntry,
  CatalogLink,
  GithubStatus,
  IconUpload,
  LoaderKind,
  PackFormat,
  PackVersion,
  PublishResult,
} from "../lib/types";
import { formatBytes, formatDateTime } from "../lib/format";
import { useLauncher } from "../state/LauncherContext";
import { Modal } from "../components/Modal";

const LOADERS: LoaderKind[] = ["vanilla", "fabric", "neoforge", "forge", "quilt"];
const FORMATS: { value: PackFormat; label: string }[] = [
  { value: "none", label: "Sin archivo (solo Minecraft + loader)" },
  { value: "mrpack", label: "Modrinth .mrpack" },
  { value: "zip", label: "ZIP de juego" },
];

function emptyVersion(): PackVersion {
  return {
    version: "1.0.0",
    minecraft: "1.21.1",
    loader: "vanilla",
    loaderVersion: null,
    format: "none",
    downloadUrl: null,
    fileName: null,
    sha256: null,
    size: null,
    changelog: "",
    releasedAt: new Date().toISOString(),
    javaMajor: null,
  };
}

function emptyEntry(): CatalogEntry {
  return {
    id: "",
    name: "",
    description: "",
    author: "",
    icon: null,
    tags: [],
    featured: false,
    retired: false,
    links: [],
    versions: [emptyVersion()],
  };
}

export function AdminPage() {
  const { catalog, config, notify, applyConfig, refreshCatalog } = useLauncher();
  const [status, setStatus] = useState<GithubStatus | null>(null);
  const [owner, setOwner] = useState(config?.github.owner ?? "");
  const [repo, setRepo] = useState(config?.github.repo ?? "");
  const [branch, setBranch] = useState(config?.github.branch ?? "main");
  const [catalogPath, setCatalogPath] = useState(config?.github.catalogPath ?? "catalog");
  const [token, setToken] = useState("");
  const [entry, setEntry] = useState<CatalogEntry>(emptyEntry);
  const [tagsText, setTagsText] = useState("");
  const [linksText, setLinksText] = useState("");
  const [iconFile, setIconFile] = useState<IconUpload | null>(null);
  const [iconPreview, setIconPreview] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<PublishResult | null>(null);
  const [retireOpen, setRetireOpen] = useState(false);

  useEffect(() => {
    api
      .githubStatus()
      .then(setStatus)
      .catch((err) => setError(errorMessage(err)));
  }, []);

  useEffect(() => {
    if (!config) return;
    setOwner(config.github.owner);
    setRepo(config.github.repo);
    setBranch(config.github.branch);
    setCatalogPath(config.github.catalogPath);
  }, [config]);

  const packs = useMemo(
    () => (catalog?.index.modpacks ?? []).slice().sort((a, b) => a.name.localeCompare(b.name)),
    [catalog],
  );

  async function saveRepo() {
    setBusy("repo");
    setError(null);
    try {
      const next = await api.githubUpdateConfig(owner.trim(), repo.trim(), branch.trim(), catalogPath.trim());
      setStatus(next);
      const saved = await api.getConfig();
      applyConfig(saved);
      notify("Repositorio del catálogo guardado.", "success");
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(null);
    }
  }

  async function connect() {
    setBusy("connect");
    setError(null);
    try {
      const next = await api.githubConnect(token.trim());
      setStatus(next);
      setToken("");
      notify(`GitHub conectado como ${next.login ?? "usuario"}.`, "success");
      const saved = await api.getConfig();
      applyConfig(saved);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(null);
    }
  }

  async function disconnect() {
    setBusy("disconnect");
    try {
      setStatus(await api.githubDisconnect());
      notify("Token de GitHub eliminado del sistema.", "info");
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(null);
    }
  }

  function updateField<K extends keyof CatalogEntry>(key: K, value: CatalogEntry[K]) {
    setEntry((current) => ({ ...current, [key]: value }));
  }

  function updateVersion(index: number, part: Partial<PackVersion>) {
    setEntry((current) => ({
      ...current,
      versions: current.versions.map((item, i) => (i === index ? { ...item, ...part } : item)),
    }));
  }

  function addVersion() {
    setEntry((current) => ({ ...current, versions: [emptyVersion(), ...current.versions] }));
  }

  function removeVersion(index: number) {
    setEntry((current) => ({
      ...current,
      versions: current.versions.filter((_, i) => i !== index),
    }));
  }

  function moveVersion(index: number, direction: -1 | 1) {
    setEntry((current) => {
      const target = index + direction;
      if (target < 0 || target >= current.versions.length) return current;
      const next = [...current.versions];
      [next[index], next[target]] = [next[target], next[index]];
      return { ...current, versions: next };
    });
  }

  function parseTags(value: string) {
    setTagsText(value);
    updateField(
      "tags",
      value
        .split(",")
        .map((item) => item.trim())
        .filter(Boolean)
        .slice(0, 20),
    );
  }

  function parseLinks(value: string): CatalogLink[] {
    return value
      .split("\n")
      .map((line) => line.trim())
      .filter(Boolean)
      .map((line) => {
        const [label, ...rest] = line.split("|");
        return { label: label.trim(), url: rest.join("|").trim() };
      })
      .filter((link) => link.label && link.url);
  }

  function syncLinks(value: string) {
    setLinksText(value);
    updateField("links", parseLinks(value));
  }

  async function chooseIcon() {
    const path = await pickFile([
      { name: "Imágenes", extensions: ["png", "jpg", "jpeg", "webp", "svg"] },
    ]);
    if (!path) return;
    setBusy("icon");
    try {
      const upload = await api.readIcon(path);
      setIconFile(upload);
      const extension = upload.fileName.split(".").pop() ?? "png";
      const mime = extension === "svg" ? "svg+xml" : extension === "jpg" ? "jpeg" : extension;
      setIconPreview(`data:image/${mime};base64,${upload.dataBase64}`);
      notify("Icono cargado. Se publicará en assets/modpacks.", "success");
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(null);
    }
  }

  async function hashVersionFile(index: number) {
    const path = await pickFile([
      { name: "Modpacks", extensions: ["mrpack", "zip"] },
    ]);
    if (!path) return;
    setBusy(`hash-${index}`);
    try {
      const hash = await api.hashFile(path);
      const extension = hash.fileName.split(".").pop()?.toLowerCase();
      updateVersion(index, {
        sha256: hash.sha256,
        size: hash.size,
        fileName: hash.fileName,
        format: extension === "mrpack" ? "mrpack" : extension === "zip" ? "zip" : entry.versions[index].format,
      });
      notify(`SHA-256 calculado: ${hash.sha256.slice(0, 12)}…`, "success");
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(null);
    }
  }

  async function validate() {
    setBusy("validate");
    setError(null);
    try {
      await api.catalogValidateEntry(entry);
      notify("La ficha es válida.", "success");
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(null);
    }
  }

  async function publish() {
    setBusy("publish");
    setError(null);
    setResult(null);
    try {
      const response = await api.publish({ entry, icon: iconFile });
      setResult(response);
      notify("Modpack publicado en GitHub.", "success");
      setIconFile(null);
      await refreshCatalog().catch(() => undefined);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(null);
    }
  }

  async function loadExisting(id: string) {
    if (!id) {
      setEntry(emptyEntry());
      setTagsText("");
      setLinksText("");
      setIconFile(null);
      setIconPreview(null);
      return;
    }
    const detail = catalog?.details[id];
    if (!detail) {
      notify("No se encontró la ficha completa de ese modpack.", "error");
      return;
    }
    const copy: CatalogEntry = JSON.parse(JSON.stringify(detail));
    // El icono remoto se conserva; solo se reemplaza si se sube uno nuevo.
    setEntry(copy);
    setTagsText(copy.tags.join(", "));
    setLinksText(copy.links.map((link) => `${link.label} | ${link.url}`).join("\n"));
    setIconFile(null);
    setIconPreview(copy.icon && copy.icon.startsWith("https://") ? copy.icon : null);
  }

  async function toggleRetired(id: string, retired: boolean) {
    setBusy(`retire-${id}`);
    try {
      await api.setRetired(id, retired);
      notify(retired ? "Modpack retirado del catálogo." : "Modpack reactivado.", "success");
      await refreshCatalog().catch(() => undefined);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(null);
    }
  }

  const canPublish = Boolean(status?.canPublish);
  const catalogUrl = status?.catalogUrl;

  return (
    <div className="page admin-page">
      <div className="page-heading">
        <div>
          <p className="eyebrow">Administración</p>
          <h1>Publicar catálogo</h1>
          <p className="page-subtitle">
            Publica y retira modpacks mediante la API de GitHub. El token tiene permiso Contents: write y nunca se
            escribe en el ejecutable ni en el catálogo.
          </p>
        </div>
        <div className="heading-actions">
          <button type="button" className="secondary-button" onClick={() => setRetireOpen(true)}>
            <ShieldCheck size={16} /> Gestionar publicados
          </button>
        </div>
      </div>

      {error && <div className="inline-error">{error}</div>}

      <div className="admin-grid">
        <section className="panel">
          <header className="panel-header">
            <div>
              <h2>
                <Github size={18} /> Repositorio y token
              </h2>
              <p>{status?.connected ? `Conectado como ${status.login}` : "Sin token de GitHub conectado"}</p>
            </div>
            <span className={`badge ${status?.canPublish ? "state-ready" : "state-error"}`}>
              {status?.canPublish ? "Listo para publicar" : "Configuración pendiente"}
            </span>
          </header>

          <div className="form-grid">
            <label className="field">
              <span>Propietario</span>
              <input value={owner} onChange={(event) => setOwner(event.target.value)} placeholder="usuario u organización" />
            </label>
            <label className="field">
              <span>Repositorio</span>
              <input value={repo} onChange={(event) => setRepo(event.target.value)} placeholder="rustcraft-catalog" />
            </label>
            <label className="field">
              <span>Rama</span>
              <input value={branch} onChange={(event) => setBranch(event.target.value)} placeholder="main" />
            </label>
            <label className="field">
              <span>Carpeta del catálogo</span>
              <input value={catalogPath} onChange={(event) => setCatalogPath(event.target.value)} placeholder="catalog" />
            </label>
          </div>
          <div className="inline-actions">
            <button type="button" className="secondary-button" onClick={() => void saveRepo()} disabled={busy === "repo"}>
              {busy === "repo" ? <Loader2 size={16} className="spin" /> : <Check size={16} />}
              Guardar repositorio
            </button>
            {catalogUrl && (
              <button type="button" className="ghost-button" onClick={() => void openExternal(catalogUrl)}>
                <ExternalLink size={15} /> Ver index.json
              </button>
            )}
          </div>

          {status?.connected ? (
            <div className="token-connected">
              <div>
                <KeyRound size={16} />
                <span>
                  Token guardado en el Administrador de credenciales de Windows
                  {status.login ? ` · ${status.login}` : ""}
                </span>
              </div>
              <button type="button" className="danger-subtle" onClick={() => void disconnect()} disabled={busy === "disconnect"}>
                {busy === "disconnect" ? <Loader2 size={15} className="spin" /> : <Unlink size={15} />}
                Desconectar
              </button>
            </div>
          ) : (
            <div className="field">
              <span>Token de GitHub (fine-grained o classic con Contents: write)</span>
              <div className="inline-input">
                <input
                  type="password"
                  value={token}
                  onChange={(event) => setToken(event.target.value)}
                  placeholder="github_pat_…"
                  autoComplete="off"
                />
                <button
                  type="button"
                  className="primary-button"
                  onClick={() => void connect()}
                  disabled={busy === "connect" || token.trim().length < 20 || !owner || !repo}
                >
                  {busy === "connect" ? <Loader2 size={16} className="spin" /> : <KeyRound size={16} />}
                  Conectar
                </button>
              </div>
              <small className="field-hint">
                El token se valida contra la API y se guarda cifrado por Windows. Solo necesita permiso de
                escritura de contenidos sobre este repositorio.
              </small>
            </div>
          )}
          {status?.message && <p className="muted small">{status.message}</p>}
        </section>

        <section className="panel">
          <header className="panel-header">
            <div>
              <h2>
                <Rocket size={18} /> Ficha del modpack
              </h2>
              <p>Los cambios se publican con un commit atómico (ficha + índice + icono)</p>
            </div>
            <select
              className="compact-select"
              defaultValue=""
              onChange={(event) => {
                void loadExisting(event.target.value);
                event.currentTarget.value = "";
              }}
            >
              <option value="">Cargar modpack existente…</option>
              {packs.map((pack) => (
                <option key={pack.id} value={pack.id}>
                  {pack.name} {pack.retired ? "(retirado)" : ""}
                </option>
              ))}
            </select>
          </header>

          <div className="form-grid">
            <label className="field">
              <span>ID único</span>
              <input
                value={entry.id}
                onChange={(event) => updateField("id", event.target.value.toLowerCase())}
                placeholder="mi-modpack"
              />
              <small className="field-hint">Minúsculas, números y guiones. No se puede cambiar al publicar.</small>
            </label>
            <label className="field">
              <span>Autor</span>
              <input value={entry.author} onChange={(event) => updateField("author", event.target.value)} />
            </label>
            <label className="field span-2">
              <span>Nombre</span>
              <input value={entry.name} onChange={(event) => updateField("name", event.target.value)} />
            </label>
            <label className="field span-2">
              <span>Descripción</span>
              <textarea
                rows={3}
                value={entry.description}
                onChange={(event) => updateField("description", event.target.value)}
              />
            </label>
            <label className="field span-2">
              <span>Etiquetas (separadas por comas)</span>
              <input value={tagsText} onChange={(event) => parseTags(event.target.value)} placeholder="fabric, aventura, ligero" />
            </label>
            <label className="field span-2">
              <span>Enlaces (una línea por enlace: Etiqueta | https://…)</span>
              <textarea
                rows={2}
                value={linksText}
                onChange={(event) => syncLinks(event.target.value)}
                placeholder="Modrinth | https://modrinth.com/modpack/…"
              />
            </label>
            <label className="check">
              <input
                type="checkbox"
                checked={entry.featured}
                onChange={(event) => updateField("featured", event.target.checked)}
              />
              Destacado en Inicio
            </label>
            <div className="icon-upload">
              <div className="icon-preview">
                {iconPreview ? <img src={iconPreview} alt="" /> : <ImagePlus size={22} />}
              </div>
              <button type="button" className="secondary-button" onClick={() => void chooseIcon()} disabled={busy === "icon"}>
                {busy === "icon" ? <Loader2 size={15} className="spin" /> : <Upload size={15} />}
                {iconFile ? "Cambiar icono" : "Subir icono"}
              </button>
              {iconFile && <small className="field-hint">{iconFile.fileName}</small>}
            </div>
          </div>
        </section>
      </div>

      <section className="panel">
        <header className="panel-header">
          <div>
            <h2>
              <FileArchive size={18} /> Versiones
            </h2>
            <p>La primera versión de la lista es la última publicada</p>
          </div>
          <button type="button" className="secondary-button" onClick={addVersion}>
            <Plus size={15} /> Añadir versión
          </button>
        </header>

        <div className="version-editor-list">
          {entry.versions.map((version, index) => (
            <article key={index} className="version-editor">
              <header>
                <div className="inline-actions">
                  <strong>Versión {index + 1}</strong>
                  {index === 0 && <span className="badge badge-accent">Última</span>}
                </div>
                <div className="inline-actions">
                  <button type="button" className="icon-button" title="Subir" onClick={() => moveVersion(index, -1)}>
                    <ArrowUp size={15} />
                  </button>
                  <button type="button" className="icon-button" title="Bajar" onClick={() => moveVersion(index, 1)}>
                    <ArrowDown size={15} />
                  </button>
                  <button
                    type="button"
                    className="icon-button danger"
                    title="Quitar versión"
                    onClick={() => removeVersion(index)}
                    disabled={entry.versions.length <= 1}
                  >
                    <Trash2 size={15} />
                  </button>
                </div>
              </header>
              <div className="form-grid">
                <label className="field">
                  <span>Versión del modpack</span>
                  <input value={version.version} onChange={(event) => updateVersion(index, { version: event.target.value })} />
                </label>
                <label className="field">
                  <span>Minecraft</span>
                  <input
                    value={version.minecraft}
                    onChange={(event) => updateVersion(index, { minecraft: event.target.value })}
                  />
                </label>
                <label className="field">
                  <span>Loader</span>
                  <select
                    value={version.loader}
                    onChange={(event) => updateVersion(index, { loader: event.target.value as LoaderKind })}
                  >
                    {LOADERS.map((loader) => (
                      <option key={loader} value={loader}>
                        {loader}
                      </option>
                    ))}
                  </select>
                </label>
                <label className="field">
                  <span>Versión del loader</span>
                  <input
                    value={version.loaderVersion ?? ""}
                    onChange={(event) => updateVersion(index, { loaderVersion: event.target.value || null })}
                    placeholder={version.loader === "vanilla" ? "No aplica" : "0.16.10"}
                    disabled={version.loader === "vanilla"}
                  />
                </label>
                <label className="field">
                  <span>Formato</span>
                  <select
                    value={version.format}
                    onChange={(event) => updateVersion(index, { format: event.target.value as PackFormat })}
                  >
                    {FORMATS.map((format) => (
                      <option key={format.value} value={format.value}>
                        {format.label}
                      </option>
                    ))}
                  </select>
                </label>
                <label className="field">
                  <span>Java requerido</span>
                  <input
                    type="number"
                    min={8}
                    max={64}
                    value={version.javaMajor ?? ""}
                    onChange={(event) =>
                      updateVersion(index, { javaMajor: event.target.value ? Number(event.target.value) : null })
                    }
                    placeholder="21"
                  />
                </label>
                {version.format !== "none" && (
                  <>
                    <label className="field span-2">
                      <span>URL de descarga HTTPS</span>
                      <input
                        value={version.downloadUrl ?? ""}
                        onChange={(event) => updateVersion(index, { downloadUrl: event.target.value || null })}
                        placeholder="https://github.com/…/releases/download/…"
                      />
                    </label>
                    <label className="field">
                      <span>SHA-256</span>
                      <input
                        value={version.sha256 ?? ""}
                        onChange={(event) => updateVersion(index, { sha256: event.target.value || null })}
                        placeholder="64 caracteres hex"
                      />
                    </label>
                    <label className="field">
                      <span>Tamaño (bytes)</span>
                      <input
                        type="number"
                        min={0}
                        value={version.size ?? 0}
                        onChange={(event) =>
                          updateVersion(index, { size: event.target.value ? Number(event.target.value) : null })
                        }
                      />
                    </label>
                    <label className="field">
                      <span>Nombre del archivo</span>
                      <input
                        value={version.fileName ?? ""}
                        onChange={(event) => updateVersion(index, { fileName: event.target.value || null })}
                      />
                    </label>
                    <div className="field">
                      <span>Calcular desde archivo</span>
                      <button
                        type="button"
                        className="secondary-button"
                        onClick={() => void hashVersionFile(index)}
                        disabled={busy === `hash-${index}`}
                      >
                        {busy === `hash-${index}` ? (
                          <Loader2 size={15} className="spin" />
                        ) : (
                          <FileArchive size={15} />
                        )}
                        Elegir y calcular SHA-256
                      </button>
                    </div>
                  </>
                )}
                <label className="field span-2">
                  <span>Changelog</span>
                  <textarea
                    rows={2}
                    value={version.changelog}
                    onChange={(event) => updateVersion(index, { changelog: event.target.value })}
                  />
                </label>
                {version.size ? (
                  <p className="muted small span-2">
                    Archivo: {version.fileName ?? "sin nombre"} · {formatBytes(version.size)} · publicado{" "}
                    {formatDateTime(version.releasedAt)}
                  </p>
                ) : null}
              </div>
            </article>
          ))}
        </div>

        <div className="publish-bar">
          <button type="button" className="secondary-button" onClick={() => void validate()} disabled={busy === "validate"}>
            {busy === "validate" ? <Loader2 size={16} className="spin" /> : <Check size={16} />}
            Validar ficha
          </button>
          <button
            type="button"
            className="primary-button"
            onClick={() => void publish()}
            disabled={busy === "publish" || !canPublish}
            title={!canPublish ? "Conecta un token con permiso de escritura" : undefined}
          >
            {busy === "publish" ? <Loader2 size={16} className="spin" /> : <Rocket size={16} />}
            Publicar en GitHub
          </button>
        </div>

        {result && (
          <div className="publish-result">
            <strong>Publicado correctamente</strong>
            <p>Commit {result.commitSha.slice(0, 12)}</p>
            <div className="inline-actions">
              {result.commitUrl.startsWith("https://") && (
                <button type="button" className="small-button" onClick={() => void openExternal(result.commitUrl)}>
                  <ExternalLink size={14} /> Ver commit
                </button>
              )}
              {result.catalogUrl && (
                <button type="button" className="small-button" onClick={() => void openExternal(result.catalogUrl as string)}>
                  <ExternalLink size={14} /> Ver catálogo
                </button>
              )}
            </div>
            <small>{result.files.join(" · ")}</small>
          </div>
        )}
      </section>

      <Modal
        open={retireOpen}
        wide
        title="Modpacks publicados"
        subtitle="Retirar oculta el modpack del catálogo sin borrar sus archivos"
        onClose={() => setRetireOpen(false)}
        footer={
          <button type="button" className="primary-button" onClick={() => setRetireOpen(false)}>
            Cerrar
          </button>
        }
      >
        {packs.length === 0 ? (
          <p className="muted">El catálogo no tiene modpacks.</p>
        ) : (
          <ul className="retire-list">
            {packs.map((pack) => (
              <li key={pack.id}>
                <div>
                  <strong>{pack.name}</strong>
                  <small>
                    {pack.id} · v{pack.latest.version} · MC {pack.latest.minecraft}
                  </small>
                </div>
                <div className="inline-actions">
                  <span className={`badge ${pack.retired ? "state-error" : "state-ready"}`}>
                    {pack.retired ? "Retirado" : "Publicado"}
                  </span>
                  <button
                    type="button"
                    className={pack.retired ? "small-button" : "danger-subtle"}
                    disabled={busy === `retire-${pack.id}` || !canPublish}
                    onClick={() => void toggleRetired(pack.id, !pack.retired)}
                  >
                    {busy === `retire-${pack.id}` ? (
                      <Loader2 size={14} className="spin" />
                    ) : pack.retired ? (
                      <RefreshCw size={14} />
                    ) : (
                      <Trash2 size={14} />
                    )}
                    {pack.retired ? "Reactivar" : "Retirar"}
                  </button>
                </div>
              </li>
            ))}
          </ul>
        )}
      </Modal>
    </div>
  );
}
