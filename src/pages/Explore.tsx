import { useMemo, useState } from "react";
import {
  CheckCircle2,
  Compass,
  Download,
  ExternalLink,
  Loader2,
  RefreshCw,
  Search,
  Sparkles,
  Tag,
} from "lucide-react";
import { api, errorMessage, openExternal } from "../lib/api";
import type { CatalogEntry, PageId, PackVersion } from "../lib/types";
import { formatBytes, formatDate, loaderLabel } from "../lib/format";
import { useLauncher } from "../state/LauncherContext";
import { Modal } from "../components/Modal";
import { ProgressBar } from "../components/ProgressBar";
import { EmptyState } from "../components/EmptyState";

export function ExplorePage({ onNavigate }: { onNavigate: (page: PageId) => void }) {
  const { catalog, instances, installs, notify, refreshCatalog, refreshInstances, install } = useLauncher();
  const [query, setQuery] = useState("");
  const [tag, setTag] = useState<string | null>(null);
  const [selected, setSelected] = useState<CatalogEntry | null>(null);
  const [installingId, setInstallingId] = useState<string | null>(null);

  const packs = (catalog?.index.modpacks ?? []).filter((pack) => !pack.retired);
  const tags = useMemo(() => {
    const set = new Set<string>();
    packs.forEach((pack) => pack.tags.forEach((item) => set.add(item)));
    return Array.from(set).sort().slice(0, 14);
  }, [packs]);

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    return packs.filter((pack) => {
      if (tag && !pack.tags.includes(tag)) return false;
      if (!needle) return true;
      return (
        pack.name.toLowerCase().includes(needle) ||
        pack.summary.toLowerCase().includes(needle) ||
        pack.author.toLowerCase().includes(needle) ||
        pack.tags.some((item) => item.toLowerCase().includes(needle))
      );
    });
  }, [packs, query, tag]);

  const installedByCatalog = useMemo(() => {
    const map = new Map<string, { name: string; ready: boolean; version: string | null }>();
    instances.forEach((instance) => {
      if (instance.source.catalogId) {
        map.set(instance.source.catalogId, {
          name: instance.name,
          ready: instance.state === "ready",
          version: instance.source.catalogVersion,
        });
      }
    });
    return map;
  }, [instances]);

  async function handleInstall(entry: CatalogEntry, version: PackVersion) {
    setInstallingId(entry.id);
    try {
      const created = await api.createFromCatalog({ modpackId: entry.id, version: version.version });
      notify(`Perfil “${created.name}” creado. Iniciando instalación…`, "success");
      setSelected(null);
      await refreshInstances();
      onNavigate("biblioteca");
      void install(created.id).catch(() => {
        /* el contexto muestra el error */
      });
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setInstallingId(null);
    }
  }

  return (
    <div className="page">
      <div className="page-heading">
        <div>
          <p className="eyebrow">Catálogo</p>
          <h1>Explorar modpacks</h1>
          <p className="page-subtitle">
            Catálogo publicado en GitHub. Cada ficha incluye hash SHA-256 y versión de Minecraft compatible.
          </p>
        </div>
        <div className="heading-actions">
          <button
            type="button"
            className="secondary-button"
            onClick={() => void refreshCatalog().catch(() => undefined)}
          >
            <RefreshCw size={16} /> Actualizar catálogo
          </button>
          {catalog?.sourceUrl && (
            <button type="button" className="ghost-button" onClick={() => void openExternal(catalog.sourceUrl as string)}>
              <ExternalLink size={15} /> Ver origen
            </button>
          )}
        </div>
      </div>

      {catalog?.warning && <div className="inline-warning">{catalog.warning}</div>}

      <div className="toolbar">
        <div className="search-field">
          <Search size={16} />
          <input
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="Buscar modpacks, autores o etiquetas…"
          />
        </div>
        <span className={`source-pill source-${catalog?.source ?? "seed"}`}>
          {catalog?.source === "remote"
            ? "Catálogo remoto"
            : catalog?.source === "cache"
              ? "Catálogo en caché"
              : "Catálogo incluido"}
        </span>
      </div>

      {tags.length > 0 && (
        <div className="tag-filter">
          <button
            type="button"
            className={`chip ${tag === null ? "active" : ""}`}
            onClick={() => setTag(null)}
          >
            <Sparkles size={13} /> Todos
          </button>
          {tags.map((item) => (
            <button
              key={item}
              type="button"
              className={`chip ${tag === item ? "active" : ""}`}
              onClick={() => setTag(tag === item ? null : item)}
            >
              <Tag size={13} /> {item}
            </button>
          ))}
        </div>
      )}

      {filtered.length === 0 ? (
        <EmptyState
          icon={<Compass size={30} />}
          title="No hay modpacks que coincidan"
          description="Prueba otra búsqueda o actualiza el catálogo. También puedes publicar tus propios modpacks desde Administración."
        />
      ) : (
        <div className="pack-grid">
          {filtered.map((pack) => {
            const installed = installedByCatalog.get(pack.id);
            return (
              <article key={pack.id} className="pack-card">
                <button type="button" className="pack-art" onClick={() => setSelected(catalog?.details[pack.id] ?? null)}>
                  {pack.icon ? <img src={pack.icon} alt="" /> : <Sparkles size={30} />}
                  {pack.featured && <span className="featured-pin">Destacado</span>}
                </button>
                <div className="pack-body">
                  <div className="pack-head">
                    <h3>{pack.name}</h3>
                    <span className="badge">v{pack.latest.version}</span>
                  </div>
                  <p>{pack.summary}</p>
                  <div className="tag-row">
                    <span className="badge">{pack.latest.minecraft}</span>
                    <span className="badge">{loaderLabel(pack.latest.loader)}</span>
                    {pack.latest.size > 0 && <span className="badge badge-muted">{formatBytes(pack.latest.size)}</span>}
                  </div>
                  <div className="pack-footer">
                    <span className="pack-author">por {pack.author || "Anónimo"}</span>
                    {installed ? (
                      <button
                        type="button"
                        className="small-button"
                        onClick={() => onNavigate("biblioteca")}
                        title={`${installed.name} · v${installed.version ?? "?"}`}
                      >
                        <CheckCircle2 size={14} /> {installed.ready ? "Instalado" : "En biblioteca"}
                      </button>
                    ) : (
                      <button
                        type="button"
                        className="small-button accent"
                        onClick={() => setSelected(catalog?.details[pack.id] ?? null)}
                      >
                        <Download size={14} /> Instalar
                      </button>
                    )}
                  </div>
                </div>
              </article>
            );
          })}
        </div>
      )}

      {selected && (
        <PackDetail
          entry={selected}
          installing={installingId === selected.id}
          liveInstall={Object.values(installs).find(
            (item) => !item.done && instances.some((i) => i.id === item.instanceId && i.source.catalogId === selected.id),
          )}
          onClose={() => setSelected(null)}
          onInstall={(version) => void handleInstall(selected, version)}
        />
      )}
    </div>
  );
}

function PackDetail({
  entry,
  installing,
  liveInstall,
  onClose,
  onInstall,
}: {
  entry: CatalogEntry;
  installing: boolean;
  liveInstall: { message: string; percent: number } | undefined;
  onClose: () => void;
  onInstall: (version: PackVersion) => void;
}) {
  const [versionKey, setVersionKey] = useState(entry.versions[0]?.version ?? "");
  const version = entry.versions.find((item) => item.version === versionKey) ?? entry.versions[0];

  return (
    <Modal
      open
      wide
      title={entry.name}
      subtitle={`por ${entry.author || "Anónimo"} · ${entry.versions.length} versiones publicadas`}
      onClose={onClose}
      footer={
        <>
          <button type="button" className="secondary-button" onClick={onClose}>
            Cerrar
          </button>
          <button
            type="button"
            className="primary-button"
            disabled={!version || installing}
            onClick={() => version && onInstall(version)}
          >
            {installing ? <Loader2 size={16} className="spin" /> : <Download size={16} />}
            Instalar {version ? `v${version.version}` : ""}
          </button>
        </>
      }
    >
      {liveInstall && (
        <div className="install-strip">
          <div className="install-strip-head">
            <span>
              <Loader2 size={15} className="spin" /> {liveInstall.message}
            </span>
            <strong>{Math.round(liveInstall.percent)}%</strong>
          </div>
          <ProgressBar percent={liveInstall.percent} />
        </div>
      )}
      <div className="pack-detail">
        <div className="pack-detail-art">
          {entry.icon ? <img src={entry.icon} alt="" /> : <Sparkles size={42} />}
        </div>
        <div className="pack-detail-body">
          <p>{entry.description || "Sin descripción."}</p>
          <div className="tag-row">
            {entry.tags.map((item) => (
              <span key={item} className="badge badge-muted">
                {item}
              </span>
            ))}
          </div>
          {entry.links.length > 0 && (
            <div className="detail-links">
              {entry.links.map((link) =>
                link.url.startsWith("https://") ? (
                  <button
                    key={link.url}
                    type="button"
                    className="link-button"
                    onClick={() => void openExternal(link.url)}
                  >
                    <ExternalLink size={14} /> {link.label}
                  </button>
                ) : null,
              )}
            </div>
          )}
        </div>
      </div>

      <div className="version-section">
        <div className="section-header compact">
          <div>
            <h3>Versiones</h3>
            <p>Se creará un perfil nuevo con la versión elegida.</p>
          </div>
          <select value={versionKey} onChange={(event) => setVersionKey(event.target.value)}>
            {entry.versions.map((item) => (
              <option key={item.version} value={item.version}>
                v{item.version} · MC {item.minecraft} · {loaderLabel(item.loader)}
              </option>
            ))}
          </select>
        </div>

        {version && (
          <div className="version-card">
            <div className="version-meta">
              <span className="badge">{version.minecraft}</span>
              <span className="badge">{loaderLabel(version.loader)}</span>
              {version.loaderVersion && <span className="badge badge-muted">{version.loaderVersion}</span>}
              {version.format !== "none" && <span className="badge badge-muted">{version.format}</span>}
              {version.javaMajor && <span className="badge badge-muted">Java {version.javaMajor}</span>}
              {version.size ? <span className="badge badge-muted">{formatBytes(version.size)}</span> : null}
              <span className="badge badge-muted">{formatDate(version.releasedAt)}</span>
            </div>
            {version.changelog && <p className="changelog">{version.changelog}</p>}
            {version.sha256 && (
              <p className="hash-line">
                SHA-256 <code>{version.sha256}</code>
              </p>
            )}
          </div>
        )}
      </div>
    </Modal>
  );
}
