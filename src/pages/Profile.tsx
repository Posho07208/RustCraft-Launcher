import { useState } from "react";
import {
  BadgeCheck,
  Check,
  KeyRound,
  Loader2,
  LogOut,
  Pencil,
  Plus,
  ShieldCheck,
  Trash2,
  UserRound,
  X,
} from "lucide-react";
import { api, errorMessage } from "../lib/api";
import type { AccountView } from "../lib/types";
import { formatUuid, statusLabel, validateUsername } from "../lib/accounts";
import { useLauncher } from "../state/LauncherContext";
import { AccountBadge } from "../components/AccountBadge";
import { PlayerAvatar } from "../components/PlayerAvatar";
import { MicrosoftLogin } from "../components/MicrosoftLogin";
import { OfflineAccountForm } from "../components/OfflineAccountForm";
import { Modal } from "../components/Modal";

type AddMode = "microsoft" | "offline" | null;

export function ProfilePage({ onOpenSettings }: { onOpenSettings: () => void }) {
  const { accounts, setAccounts, notify } = useLauncher();
  const [busyId, setBusyId] = useState<string | null>(null);
  const [confirmId, setConfirmId] = useState<string | null>(null);
  const [renameId, setRenameId] = useState<string | null>(null);
  const [renameValue, setRenameValue] = useState("");
  const [addMode, setAddMode] = useState<AddMode>(null);
  const [error, setError] = useState<string | null>(null);

  const list = accounts?.accounts ?? [];
  const active = list.find((item) => item.id === accounts?.activeId) ?? null;
  const others = list.filter((item) => item.id !== active?.id);
  const capabilities = accounts?.capabilities;

  async function switchTo(account: AccountView) {
    setBusyId(account.id);
    setError(null);
    try {
      const state = await api.setActiveAccount(account.id);
      setAccounts(state);
      if (state.notice) notify(state.notice, "info");
      else notify(`Cuenta activa: ${account.name}.`, "success");
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusyId(null);
    }
  }

  async function remove(account: AccountView) {
    setBusyId(account.id);
    setError(null);
    try {
      const state = await api.removeAccount(account.id);
      setAccounts(state);
      setConfirmId(null);
      notify(
        account.kind === "microsoft"
          ? `Sesión de ${account.name} cerrada; su token se eliminó del almacén seguro.`
          : `Cuenta ${account.name} eliminada. Tus perfiles y mundos no se tocaron.`,
        "info",
      );
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusyId(null);
    }
  }

  async function saveRename(account: AccountView) {
    const problem = validateUsername(renameValue);
    if (problem) {
      setError(problem);
      return;
    }
    setBusyId(account.id);
    setError(null);
    try {
      setAccounts(await api.renameOfflineAccount(account.id, renameValue));
      setRenameId(null);
      notify("Nombre actualizado.", "success");
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusyId(null);
    }
  }

  return (
    <div className="page profile-page">
      <div className="page-heading">
        <div>
          <p className="eyebrow">Cuentas</p>
          <h1>Perfil</h1>
          <p className="page-subtitle">
            Administra tus cuentas Premium (Microsoft) y No Premium (locales). Cambiar de cuenta no afecta a tus
            perfiles, configuración ni mundos.
          </p>
        </div>
        <div className="heading-actions">
          <button type="button" className="secondary-button" onClick={() => setAddMode("microsoft")}>
            <Plus size={16} /> Cuenta Microsoft
          </button>
          <button type="button" className="secondary-button" onClick={() => setAddMode("offline")}>
            <Plus size={16} /> Cuenta No Premium
          </button>
        </div>
      </div>

      {error && <div className="inline-error">{error}</div>}

      {!active ? (
        <section className="account-card">
          <div className="account-hero">
            <div className="account-skin empty">
              <UserRound size={44} />
            </div>
            <div className="account-info">
              <span className="kind-badge kind-offline">SIN SESIÓN</span>
              <h2>Sin cuenta activa</h2>
              <p className="muted">
                Sin cuenta puedes explorar, descargar, instalar y administrar perfiles. Para jugar, inicia sesión con
                Microsoft (necesitas Minecraft: Java Edition) o crea una cuenta No Premium.
              </p>
            </div>
          </div>
        </section>
      ) : (
        <section className="account-card">
          <div className="account-hero">
            <div className="account-skin">
              <PlayerAvatar id={active.id} skinUrl={active.skinUrl} size={96} />
            </div>
            <div className="account-info">
              <div className="inline-badges">
                <AccountBadge kind={active.kind} />
                <span className={`badge ${active.kind === "microsoft" && active.status === "verified" ? "state-ready" : "badge-muted"}`}>
                  {active.kind === "microsoft" && active.status === "verified" && <BadgeCheck size={13} />}
                  {active.kind === "microsoft"
                    ? active.status === "verified"
                      ? "Premium verificado"
                      : statusLabel(active.kind, active.status)
                    : "Cuenta No Premium (Offline)"}
                </span>
              </div>
              <h2>{active.name}</h2>
              <p className="uuid">UUID {formatUuid(active.id)}</p>
              {active.kind === "microsoft" ? (
                <p className="muted small">
                  Cuenta Microsoft con perfil de Minecraft: Java Edition. La sesión se renueva automáticamente y la
                  licencia se vuelve a comprobar al iniciar el juego.
                </p>
              ) : (
                <p className="muted small offline-note">
                  Estás jugando en modo local. Puedes jugar en un jugador y en servidores que permitan cuentas no
                  premium (<code>online-mode=false</code>). Esta cuenta no tiene licencia oficial ni skin oficial.
                </p>
              )}
            </div>
          </div>
          <div className="account-actions">
            {active.kind === "microsoft" && (
              <button type="button" className="secondary-button" onClick={onOpenSettings}>
                <KeyRound size={16} /> Client ID y tenant
              </button>
            )}
            {confirmId === active.id ? (
              <ConfirmRemove account={active} busy={busyId === active.id} onConfirm={() => void remove(active)} onCancel={() => setConfirmId(null)} />
            ) : (
              <button type="button" className="danger-subtle" onClick={() => setConfirmId(active.id)}>
                {active.kind === "microsoft" ? <LogOut size={16} /> : <Trash2 size={16} />}
                {active.kind === "microsoft" ? "Cerrar sesión" : "Eliminar cuenta"}
              </button>
            )}
          </div>
        </section>
      )}

      {capabilities && (
        <section className="panel">
          <header className="panel-header">
            <div>
              <h2>Qué puedes hacer ahora</h2>
              <p>Lo decide el launcher (Rust) según la cuenta activa</p>
            </div>
          </header>
          <ul className="capability-list">
            <Capability ok={capabilities.browse} label="Explorar el catálogo" />
            <Capability ok={capabilities.download} label="Descargar modpacks" />
            <Capability ok={capabilities.install} label="Instalar Minecraft y loaders" />
            <Capability ok={capabilities.manage} label="Administrar perfiles y mods" />
            <Capability ok={capabilities.play} label="Jugar" />
          </ul>
          {capabilities.playBlockedReason && <p className="muted small">{capabilities.playBlockedReason}</p>}
        </section>
      )}

      <section className="panel">
        <header className="panel-header">
          <div>
            <h2>Cuentas guardadas</h2>
            <p>{list.length === 0 ? "Aún no hay cuentas" : `${list.length} cuenta${list.length === 1 ? "" : "s"} · cambia de una a otra al instante`}</p>
          </div>
        </header>
        {others.length === 0 ? (
          <p className="muted small">
            {list.length === 0
              ? "Añade una cuenta Microsoft o crea una cuenta No Premium con los botones de arriba."
              : "No tienes otras cuentas guardadas. Puedes añadir una cuenta Microsoft o No Premium con los botones de arriba."}
          </p>
        ) : (
          <ul className="account-list">
            {others.map((account) => (
              <li key={account.id} className="account-row">
                <span className="account-row-avatar">
                  <PlayerAvatar id={account.id} skinUrl={account.skinUrl} size={40} />
                </span>
                <div className="account-row-meta">
                  {renameId === account.id ? (
                    <div className="rename-box">
                      <input
                        value={renameValue}
                        autoFocus
                        spellCheck={false}
                        onChange={(event) => setRenameValue(event.target.value)}
                        onKeyDown={(event) => {
                          if (event.key === "Enter") void saveRename(account);
                          if (event.key === "Escape") setRenameId(null);
                        }}
                      />
                      <button type="button" className="icon-button" aria-label="Guardar nombre" onClick={() => void saveRename(account)}>
                        <Check size={16} />
                      </button>
                      <button type="button" className="icon-button" aria-label="Cancelar" onClick={() => setRenameId(null)}>
                        <X size={16} />
                      </button>
                    </div>
                  ) : (
                    <strong>{account.name}</strong>
                  )}
                  <small>{statusLabel(account.kind, account.status)}</small>
                  {renameId === account.id && (
                    <small className="muted">Al cambiar el nombre cambia también el UUID offline: los datos de jugador de tus mundos anteriores quedan asociados al nombre viejo.</small>
                  )}
                </div>
                <AccountBadge kind={account.kind} compact />
                <div className="account-row-actions">
                  {confirmId === account.id ? (
                    <ConfirmRemove account={account} busy={busyId === account.id} onConfirm={() => void remove(account)} onCancel={() => setConfirmId(null)} />
                  ) : (
                    <>
                      <button type="button" className="secondary-button" disabled={busyId === account.id} onClick={() => void switchTo(account)}>
                        {busyId === account.id ? <Loader2 size={15} className="spin" /> : null}
                        Usar esta cuenta
                      </button>
                      {account.kind === "offline" && (
                        <button
                          type="button"
                          className="icon-button"
                          aria-label={`Renombrar ${account.name}`}
                          onClick={() => {
                            setRenameId(account.id);
                            setRenameValue(account.name);
                            setError(null);
                          }}
                        >
                          <Pencil size={15} />
                        </button>
                      )}
                      <button
                        type="button"
                        className="icon-button"
                        aria-label={account.kind === "microsoft" ? `Cerrar sesión de ${account.name}` : `Eliminar ${account.name}`}
                        onClick={() => setConfirmId(account.id)}
                      >
                        {account.kind === "microsoft" ? <LogOut size={15} /> : <Trash2 size={15} />}
                      </button>
                    </>
                  )}
                </div>
              </li>
            ))}
          </ul>
        )}
      </section>

      <section className="panel security-panel">
        <header className="panel-header">
          <div>
            <h2>
              <ShieldCheck size={18} /> Cómo se protegen tus cuentas
            </h2>
            <p>Sin contraseñas almacenadas y sin tokens en el ejecutable</p>
          </div>
        </header>
        <ul className="security-list">
          <li>Cuentas Premium: el inicio de sesión lo gestiona Microsoft; RustCraft nunca ve tu contraseña.</li>
          <li>El refresh token de cada cuenta Microsoft se guarda en el almacén seguro del sistema (Administrador de credenciales de Windows), nunca en archivos.</li>
          <li>El token de Minecraft vive solo en memoria y se renueva antes de caducar.</li>
          <li>Cuentas No Premium: solo guardan un nombre y su UUID local. No tienen contraseña ni licencia, y no se hacen pasar por una cuenta oficial.</li>
          <li>Eliminar una cuenta o cerrar sesión no borra perfiles, instalaciones ni mundos.</li>
        </ul>
      </section>

      <Modal
        open={addMode === "microsoft"}
        title="Añadir cuenta Microsoft (Premium)"
        subtitle="Inicio de sesión oficial. Se verificará que la cuenta tenga Minecraft: Java Edition."
        onClose={() => setAddMode(null)}
      >
        <MicrosoftLogin label="Iniciar sesión con Microsoft" onFinished={() => setAddMode(null)} />
      </Modal>
      <Modal
        open={addMode === "offline"}
        title="Crear cuenta No Premium"
        subtitle="Cuenta local: solo un nombre de usuario. No es una licencia oficial de Minecraft."
        onClose={() => setAddMode(null)}
      >
        <OfflineAccountForm autoFocus onCreated={() => setAddMode(null)} />
      </Modal>
    </div>
  );
}

function Capability({ ok, label }: { ok: boolean; label: string }) {
  return (
    <li className={ok ? "cap-ok" : "cap-blocked"}>
      {ok ? <Check size={14} /> : <X size={14} />}
      {label}
    </li>
  );
}

function ConfirmRemove({
  account,
  busy,
  onConfirm,
  onCancel,
}: {
  account: AccountView;
  busy: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  return (
    <span className="confirm-box">
      <span className="small">
        {account.kind === "microsoft" ? "¿Cerrar sesión?" : "¿Eliminar cuenta?"}
      </span>
      <button type="button" className="danger-subtle" disabled={busy} onClick={onConfirm}>
        {busy ? <Loader2 size={15} className="spin" /> : <Check size={15} />} Confirmar
      </button>
      <button type="button" className="secondary-button" disabled={busy} onClick={onCancel}>
        Cancelar
      </button>
    </span>
  );
}
