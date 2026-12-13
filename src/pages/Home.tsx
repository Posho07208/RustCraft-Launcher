import { useState } from "react";
import {
  ArrowRight,
  Bell,
  Box,
  Clock3,
  Cpu,
  Download,
  Gamepad2,
  HardDrive,
  Loader2,
  Play,
  RefreshCw,
  Sparkles,
  Square,
  UserRound,
} from "lucide-react";
import { formatBytes, formatDuration, loaderLabel, relativeTime, stateLabel } from "../lib/format";
import { api, errorMessage } from "../lib/api";
import type { PageId } from "../lib/types";
import { useLauncher } from "../state/LauncherContext";
import { ProgressBar } from "../components/ProgressBar";
import { EmptyState } from "../components/EmptyState";

export function HomePage({ onNavigate }: { onNavigate: (page: PageId) => void }) {
  const {
    activeInstance,
    instances,
    catalog,
    installs,
    running,
    account,
    accounts,
    config,
    notify,
    play,
    install,
    stop,
    selectInstance,
    refreshInstances,
  } = useLauncher();
  const [busy, setBusy] = useState<string | null>(null);

  const news = catalog?.index.news ?? [];
  const featured = (catalog?.index.modpacks ?? []).filter((pack) => pack.featured && !pack.retired).slice(0, 4);
  const updates = instances.filter((instance) => instance.update);
  const installState = activeInstance ? installs[activeInstance.id] : undefined;
  const isRunning = activeInstance ? running[activeInstance.id] !== undefined : false;
  const isInstalling = Boolean(installState && !installState.done);

  async function handlePlay() {
    if (!activeInstance) return;
    if (!isRunning && !account) {
      notify(accounts?.capabilities.playBlockedReason ?? "Selecciona o crea una cuenta en Perfil para jugar.", "error");
      onNavigate("perfil");
      return;
    }
    setBusy("play");
    try {
      if (isRunning) {
        await stop(activeInstance.id);
      } else if (activeInstance.state !== "ready") {
        setBusy("install");
        await install(activeInstance.id);
        setBusy("play");
        await play(activeInstance.id);
      } else {
        await play(activeInstance.id);
      }
    } catch {
      /* el contexto ya muestra el error */
    } finally {
      setBusy(null);
    }
  }

  async function handleInstall() {
    if (!activeInstance) return;
    setBusy("install");
    try {
      await install(activeInstance.id);
    } catch {
      /* el contexto ya muestra el error */
    } finally {
      setBusy(null);
    }
  }

  async function handleUpdate(id: string) {
    setBusy(`update-${id}`);
    try {
      await api.updateInstance(id);
      notify("Modpack actualizado.", "success");
      await refreshInstances();
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setBusy(null);
    }
  }

  const playLabel = isRunning
    ? "Detener"
    : activeInstance?.state === "ready"
      ? "Jugar"
      : isInstalling
        ? "Instalando…"
        : "Instalar y jugar";

  return (
    <div className="page home-page">
      <div className="page-heading">
        <div>
          <p className="eyebrow">Tu launcher, tu mundo</p>
          <h1>Hola{account ? `, ${account.name}` : ""}</h1>
          <p className="page-subtitle">
            Minecraft moderno con perfiles aislados, modpacks verificados y actualizaciones desde GitHub.
          </p>
        </div>
        <div className="heading-actions">
          <button type="button" className="ghost-button" onClick={() => onNavigate("perfil")}>
            <UserRound size={16} />
            {account ? (account.kind === "microsoft" ? "Cuenta Premium" : "Cuenta No Premium") : "Elegir cuenta"}
          </button>
        </div>
      </div>

      {activeInstance ? (
        <section className="hero">
          <div className="hero-glow" aria-hidden />
          <div className="hero-content">
            <div className="hero-top">
              <div className="hero-icon">
                {activeInstance.icon ? (
                  <img src={activeInstance.icon} alt="" />
                ) : (
                  <Box size={40} />
                )}
              </div>
              <div className="hero-title">
                <div className="hero-badges">
                  <span className={`badge state-${activeInstance.state}`}>{stateLabel(activeInstance.state)}</span>
                  <span className="badge">{activeInstance.mcVersion}</span>
                  <span className="badge">{loaderLabel(activeInstance.loader)}</span>
                  {activeInstance.update && <span className="badge badge-accent">Actualización disponible</span>}
                </div>
                <h2>{activeInstance.name}</h2>
                <p>{activeInstance.description || "Perfil de Minecraft listo para jugar."}</p>
              </div>
            </div>

            {isInstalling && installState && (
              <div className="install-strip">
                <div className="install-strip-head">
                  <span>
                    <Loader2 size={15} className="spin" /> {installState.message}
                  </span>
                  <strong>{Math.round(installState.percent)}%</strong>
                </div>
                <ProgressBar percent={installState.percent} />
              </div>
            )}

            {activeInstance.lastError && activeInstance.state === "error" && (
              <div className="inline-error">{activeInstance.lastError}</div>
            )}

            <div className="hero-actions">
              <button
                type="button"
                className={`play-button ${isRunning ? "danger" : ""}`}
                onClick={() => void handlePlay()}
                disabled={busy === "play" || isInstalling}
              >
                {busy === "play" ? (
                  <Loader2 size={20} className="spin" />
                ) : isRunning ? (
                  <Square size={18} />
                ) : (
                  <Play size={20} fill="currentColor" />
                )}
                {playLabel}
              </button>
              {activeInstance.state !== "ready" && !isInstalling && (
                <button
                  type="button"
                  className="secondary-button"
                  onClick={() => void handleInstall()}
                  disabled={busy === "install"}
                >
                  {busy === "install" ? <Loader2 size={16} className="spin" /> : <Download size={16} />}
                  Reinstalar
                </button>
              )}
              {activeInstance.update && (
                <button
                  type="button"
                  className="secondary-button"
                  onClick={() => void handleUpdate(activeInstance.id)}
                  disabled={busy === `update-${activeInstance.id}`}
                >
                  {busy === `update-${activeInstance.id}` ? (
                    <Loader2 size={16} className="spin" />
                  ) : (
                    <RefreshCw size={16} />
                  )}
                  Actualizar a {activeInstance.update.latestVersion}
                </button>
              )}
            </div>

            <div className="hero-stats">
              <div>
                <Clock3 size={16} />
                <span>Tiempo jugado</span>
                <strong>{formatDuration(activeInstance.playTimeSeconds)}</strong>
              </div>
              <div>
                <Cpu size={16} />
                <span>Memoria</span>
                <strong>{activeInstance.overrides.memoryMb ?? config?.memoryMb ?? 4096} MB</strong>
              </div>
              <div>
                <HardDrive size={16} />
                <span>Tamaño</span>
                <strong>{formatBytes(activeInstance.sizeBytes)}</strong>
              </div>
              <div>
                <Gamepad2 size={16} />
                <span>Última sesión</span>
                <strong>{relativeTime(activeInstance.lastPlayedAt)}</strong>
              </div>
            </div>
          </div>
          <div className="hero-side">
            <h3>Seleccionar perfil</h3>
            <div className="instance-rail">
              {instances.map((instance) => (
                <button
                  key={instance.id}
                  type="button"
                  className={`rail-item ${instance.id === activeInstance.id ? "active" : ""}`}
                  onClick={() => void selectInstance(instance.id)}
                >
                  <span className="rail-icon">
                    {instance.icon ? <img src={instance.icon} alt="" /> : <Box size={18} />}
                  </span>
                  <span>
                    <strong>{instance.name}</strong>
                    <small>
                      {instance.mcVersion} · {loaderLabel(instance.loader)}
                    </small>
                  </span>
                </button>
              ))}
            </div>
            <button type="button" className="ghost-button full" onClick={() => onNavigate("biblioteca")}>
              Gestionar biblioteca <ArrowRight size={15} />
            </button>
          </div>
        </section>
      ) : (
        <section className="hero hero-empty">
          <div className="hero-content">
            <EmptyState
              icon={<Box size={30} />}
              title="Aún no tienes perfiles"
              description="Explora el catálogo, instala un modpack o crea un perfil manual con la versión de Minecraft y el loader que prefieras."
              action={
                <button type="button" className="primary-button" onClick={() => onNavigate("explorar")}>
                  <Sparkles size={17} /> Explorar catálogo
                </button>
              }
            />
          </div>
        </section>
      )}

      <div className="home-grid">
        <section className="panel">
          <header className="panel-header">
            <div>
              <h2>
                <Bell size={18} /> Novedades
              </h2>
              <p>Anuncios publicados en el catálogo</p>
            </div>
          </header>
          {news.length === 0 ? (
            <p className="muted">No hay novedades publicadas.</p>
          ) : (
            <ul className="news-list">
              {news.slice(0, 4).map((item) => (
                <li key={item.id}>
                  <div className="news-dot" />
                  <div>
                    <div className="news-title">
                      <strong>{item.title}</strong>
                      {item.pinned && <span className="badge badge-accent">Fijado</span>}
                      <time>{relativeTime(item.date)}</time>
                    </div>
                    <p>{item.body}</p>
                  </div>
                </li>
              ))}
            </ul>
          )}
        </section>

        <section className="panel">
          <header className="panel-header">
            <div>
              <h2>
                <RefreshCw size={18} /> Actualizaciones
              </h2>
              <p>Perfiles con una versión nueva en el catálogo</p>
            </div>
          </header>
          {updates.length === 0 ? (
            <p className="muted">Todos tus perfiles están al día.</p>
          ) : (
            <ul className="update-list">
              {updates.map((instance) => (
                <li key={instance.id}>
                  <div>
                    <strong>{instance.name}</strong>
                    <small>
                      {instance.version} → {instance.update?.latestVersion} ·{" "}
                      {instance.update?.latestMc}
                    </small>
                  </div>
                  <button
                    type="button"
                    className="small-button"
                    disabled={busy === `update-${instance.id}`}
                    onClick={() => void handleUpdate(instance.id)}
                  >
                    {busy === `update-${instance.id}` ? (
                      <Loader2 size={14} className="spin" />
                    ) : (
                      "Actualizar"
                    )}
                  </button>
                </li>
              ))}
            </ul>
          )}
        </section>
      </div>

      {featured.length > 0 && (
        <section className="section">
          <header className="section-header">
            <div>
              <h2>Destacados del catálogo</h2>
              <p>Perfiles listos para instalar con un clic</p>
            </div>
            <button type="button" className="ghost-button" onClick={() => onNavigate("explorar")}>
              Ver todos <ArrowRight size={15} />
            </button>
          </header>
          <div className="featured-grid">
            {featured.map((pack) => (
              <article key={pack.id} className="featured-card">
                <div className="featured-art">
                  {pack.icon ? <img src={pack.icon} alt="" /> : <Sparkles size={26} />}
                </div>
                <div className="featured-body">
                  <h3>{pack.name}</h3>
                  <p>{pack.summary}</p>
                  <div className="tag-row">
                    <span className="badge">{pack.latest.minecraft}</span>
                    <span className="badge">{loaderLabel(pack.latest.loader)}</span>
                    {pack.tags.slice(0, 2).map((tag) => (
                      <span key={tag} className="badge badge-muted">
                        {tag}
                      </span>
                    ))}
                  </div>
                  <button type="button" className="small-button" onClick={() => onNavigate("explorar")}>
                    Ver detalles
                  </button>
                </div>
              </article>
            ))}
          </div>
        </section>
      )}
    </div>
  );
}
