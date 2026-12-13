import { useMemo, useState } from "react";
import {
  CheckCircle2,
  Download,
  FileText,
  Loader2,
  PauseCircle,
  ScrollText,
  Trash2,
  XCircle,
} from "lucide-react";
import { api, errorMessage } from "../lib/api";
import { formatBytes, formatSpeed } from "../lib/format";
import { useLauncher } from "../state/LauncherContext";
import { EmptyState } from "../components/EmptyState";
import { Modal } from "../components/Modal";
import { ProgressBar } from "../components/ProgressBar";

export function DownloadsPage() {
  const { downloads, installs, instances, logs, notify, clearInstall, clearDownloads } = useLauncher();
  const [logTarget, setLogTarget] = useState<string | null>(null);

  const downloadList = useMemo(
    () =>
      Object.values(downloads).sort((a, b) => {
        const rank = (status: string) => (status === "running" ? 0 : status === "queued" ? 1 : 2);
        return rank(a.status) - rank(b.status) || a.label.localeCompare(b.label);
      }),
    [downloads],
  );
  const installList = useMemo(() => Object.values(installs).reverse(), [installs]);

  const activeDownloads = downloadList.filter((item) => item.status === "running" || item.status === "queued");
  const activeInstalls = installList.filter((item) => !item.done);
  const nameFor = (id: string) => instances.find((item) => item.id === id)?.name ?? id;

  async function cancel(id: string) {
    try {
      await api.cancelDownload(id);
      notify("Descarga cancelada.", "info");
    } catch (error) {
      notify(errorMessage(error), "error");
    }
  }

  async function cancelAll() {
    try {
      await api.cancelAllDownloads();
      notify("Se cancelaron todas las descargas activas.", "info");
    } catch (error) {
      notify(errorMessage(error), "error");
    }
  }

  return (
    <div className="page">
      <div className="page-heading">
        <div>
          <p className="eyebrow">Descargas</p>
          <h1>Actividad en tiempo real</h1>
          <p className="page-subtitle">
            Progreso de instalaciones, bibliotecas, assets y paquetes. Las descargas reanudan con HTTP Range si se
            interrumpen.
          </p>
        </div>
        <div className="heading-actions">
          {activeDownloads.length > 0 && (
            <button type="button" className="danger-subtle" onClick={() => void cancelAll()}>
              <PauseCircle size={16} /> Cancelar todo
            </button>
          )}
          {downloadList.length > 0 && (
            <button type="button" className="ghost-button" onClick={clearDownloads}>
              <Trash2 size={15} /> Limpiar lista
            </button>
          )}
        </div>
      </div>

      {activeDownloads.length + activeInstalls.length === 0 && installList.length === 0 && downloadList.length === 0 ? (
        <EmptyState
          icon={<Download size={30} />}
          title="No hay descargas todavía"
          description="Al instalar un perfil verás aquí cada archivo, su velocidad y el progreso por etapas."
        />
      ) : (
        <div className="downloads-grid">
          <section className="panel">
            <header className="panel-header">
              <div>
                <h2>
                  <Loader2 size={18} className={activeInstalls.length > 0 ? "spin" : ""} /> Instalaciones
                </h2>
                <p>{activeInstalls.length} en curso · {installList.length} en esta sesión</p>
              </div>
            </header>
            {installList.length === 0 ? (
              <p className="muted">No hay instalaciones en esta sesión.</p>
            ) : (
              <ul className="install-list">
                {installList.map((item) => {
                  const logLines = logs[item.instanceId] ?? [];
                  return (
                    <li key={item.instanceId} className={item.done ? "finished" : ""}>
                      <div className="install-row">
                        <div className="install-name">
                          <strong>{nameFor(item.instanceId)}</strong>
                          <small>{item.message}</small>
                        </div>
                        <span className={`badge ${item.error ? "state-error" : item.done ? "state-ready" : ""}`}>
                          {item.error ? "Error" : item.done ? "Completado" : `${Math.round(item.percent)}%`}
                        </span>
                      </div>
                      <ProgressBar
                        percent={item.percent}
                        tone={item.error ? "danger" : item.done ? "cool" : "accent"}
                        indeterminate={!item.done && !item.error && item.percent <= 0}
                      />
                      <div className="install-foot">
                        <span className="muted small">
                          {item.stage} · {item.current && item.total ? `${item.current}/${item.total}` : "—"}
                        </span>
                        <div className="inline-actions">
                          {logLines.length > 0 && (
                            <button type="button" className="link-button" onClick={() => setLogTarget(item.instanceId)}>
                              <ScrollText size={14} /> Ver registro ({logLines.length})
                            </button>
                          )}
                          {(item.done || item.error) && (
                            <button type="button" className="link-button" onClick={() => clearInstall(item.instanceId)}>
                              <Trash2 size={13} /> Quitar
                            </button>
                          )}
                        </div>
                      </div>
                      {item.error && <p className="mini-error">{item.error}</p>}
                    </li>
                  );
                })}
              </ul>
            )}
          </section>

          <section className="panel">
            <header className="panel-header">
              <div>
                <h2>
                  <Download size={18} /> Archivos
                </h2>
                <p>{activeDownloads.length} activos · {downloadList.length} en esta sesión</p>
              </div>
            </header>
            {downloadList.length === 0 ? (
              <p className="muted">No hay descargas de archivos en esta sesión.</p>
            ) : (
              <ul className="download-list">
                {downloadList.map((item) => (
                  <li key={item.id}>
                    <div className="download-row">
                      <div className="download-name">
                        <strong>{item.label}</strong>
                        <small>
                          {item.total > 0
                            ? `${formatBytes(item.downloaded)} de ${formatBytes(item.total)}`
                            : formatBytes(item.downloaded)}
                          {item.status === "running" ? ` · ${formatSpeed(item.speedBps)}` : ""}
                        </small>
                      </div>
                      <span className={`status-dot status-${item.status}`}>
                        {item.status === "done" ? (
                          <CheckCircle2 size={15} />
                        ) : item.status === "error" ? (
                          <XCircle size={15} />
                        ) : item.status === "cancelled" ? (
                          <PauseCircle size={15} />
                        ) : (
                          <Loader2 size={15} className="spin" />
                        )}
                        {item.status === "running"
                          ? "Descargando"
                          : item.status === "queued"
                            ? "En cola"
                            : item.status === "done"
                              ? "Listo"
                              : item.status === "cancelled"
                                ? "Cancelado"
                                : "Error"}
                      </span>
                    </div>
                    <ProgressBar
                      percent={item.percent}
                      tone={item.status === "error" ? "danger" : item.status === "done" ? "cool" : "accent"}
                      indeterminate={item.status === "running" && item.total === 0}
                    />
                    <div className="download-foot">
                      <span className="muted small">{item.error ?? `${Math.round(item.percent)}%`}</span>
                      {(item.status === "running" || item.status === "queued") && (
                        <button type="button" className="link-button" onClick={() => void cancel(item.id)}>
                          Cancelar
                        </button>
                      )}
                    </div>
                  </li>
                ))}
              </ul>
            )}
          </section>
        </div>
      )}

      {installList.length > 0 && (
        <p className="muted small">
          Consejo: puedes cerrar RustCraft mientras Minecraft se ejecuta si activas “Cerrar el launcher al jugar” en
          Configuración. Las descargas se reanudan al volver a abrir.
        </p>
      )}

      <Modal
        open={logTarget !== null}
        wide
        title="Registro de instalación"
        subtitle={logTarget ? nameFor(logTarget) : ""}
        onClose={() => setLogTarget(null)}
        footer={
          <button type="button" className="primary-button" onClick={() => setLogTarget(null)}>
            Cerrar
          </button>
        }
      >
        <div className="log-view">
          {(logTarget ? logs[logTarget] ?? [] : []).map((line, index) => (
            <div key={index} className={line.toLowerCase().includes("error") ? "log-error" : ""}>
              <span>{String(index + 1).padStart(3, "0")}</span>
              {line}
            </div>
          ))}
          {logTarget && (logs[logTarget]?.length ?? 0) === 0 && (
            <p className="muted">
              <FileText size={15} /> Sin líneas de registro.
            </p>
          )}
        </div>
      </Modal>
    </div>
  );
}
