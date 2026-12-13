import { useEffect, useState } from "react";
import {
  BadgeCheck,
  ClipboardCopy,
  ExternalLink,
  KeyRound,
  Loader2,
  LogIn,
  LogOut,
  ShieldCheck,
  UserRound,
} from "lucide-react";
import { api, errorMessage, openExternal } from "../lib/api";
import type { AuthStatus, DeviceCode } from "../lib/types";
import { useLauncher } from "../state/LauncherContext";
import { EmptyState } from "../components/EmptyState";

export function ProfilePage({ onOpenSettings }: { onOpenSettings: () => void }) {
  const { account, setAccount, notify } = useLauncher();
  const [status, setStatus] = useState<AuthStatus | null>(null);
  const [device, setDevice] = useState<DeviceCode | null>(null);
  const [waiting, setWaiting] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    api
      .authStatus()
      .then(setStatus)
      .catch((err) => setError(errorMessage(err)));
  }, [account]);

  useEffect(() => {
    if (!status?.hasStoredSession || account) return;
    api
      .authRestore()
      .then((restored) => {
        if (restored) {
          setAccount(restored);
          notify(`Sesión restaurada como ${restored.name}.`, "success");
        }
      })
      .catch(() => {
        /* sin client id o refresh expirado: se ignora */
      });
  }, [status?.hasStoredSession, account, setAccount, notify]);

  async function startLogin() {
    setBusy(true);
    setError(null);
    setDevice(null);
    try {
      const code = await api.authStart();
      setDevice(code);
      setWaiting(true);
      void api
        .authComplete(code.deviceCode)
        .then((logged) => {
          setAccount(logged);
          notify(`Sesión iniciada como ${logged.name}.`, "success");
          setDevice(null);
        })
        .catch((err) => {
          setError(errorMessage(err));
          setDevice(null);
        })
        .finally(() => {
          setWaiting(false);
          setBusy(false);
        });
    } catch (err) {
      setError(errorMessage(err));
      setBusy(false);
    }
  }

  async function logout() {
    setBusy(true);
    try {
      await api.authLogout();
      setAccount(null);
      setStatus(await api.authStatus());
      notify("Sesión cerrada. El refresh token se eliminó del sistema.", "info");
    } catch (err) {
      notify(errorMessage(err), "error");
    } finally {
      setBusy(false);
    }
  }

  async function copyCode() {
    if (!device) return;
    try {
      await navigator.clipboard.writeText(device.userCode);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 2000);
    } catch {
      notify("No se pudo copiar. Selecciona el código manualmente.", "error");
    }
  }

  return (
    <div className="page profile-page">
      <div className="page-heading">
        <div>
          <p className="eyebrow">Cuenta</p>
          <h1>Perfil de Microsoft</h1>
          <p className="page-subtitle">
            Inicio de sesión oficial de Microsoft con flujo de código de dispositivo. RustCraft nunca ve tu contraseña.
          </p>
        </div>
        <div className="heading-actions">
          <span className="badge badge-muted">
            <ShieldCheck size={13} /> Credenciales protegidas por Windows
          </span>
        </div>
      </div>

      {error && <div className="inline-error">{error}</div>}

      {!status ? (
        <EmptyState icon={<UserRound size={28} />} title="Consultando cuenta" description="Un momento…" />
      ) : account ? (
        <section className="account-card">
          <div className="account-hero">
            <div className="account-skin">
              {account.skinUrl ? (
                <img src={account.skinUrl} alt={`Skin de ${account.name}`} />
              ) : (
                <UserRound size={44} />
              )}
            </div>
            <div className="account-info">
              <span className="badge state-ready">
                <BadgeCheck size={13} /> Microsoft conectado
              </span>
              <h2>{account.name}</h2>
              <p className="uuid">UUID {account.id}</p>
              <p className="muted small">
                La sesión se renueva automáticamente. Si Microsoft requiere volver a iniciar sesión, RustCraft lo
                pedirá al lanzar Minecraft.
              </p>
            </div>
          </div>
          <div className="account-actions">
            <button type="button" className="secondary-button" onClick={onOpenSettings}>
              <KeyRound size={16} /> Client ID y tenant
            </button>
            <button type="button" className="danger-subtle" onClick={() => void logout()} disabled={busy}>
              {busy ? <Loader2 size={16} className="spin" /> : <LogOut size={16} />}
              Cerrar sesión
            </button>
          </div>
        </section>
      ) : (
        <section className="account-card">
          <div className="account-hero">
            <div className="account-skin empty">
              <UserRound size={44} />
            </div>
            <div className="account-info">
              <span className={`badge ${status.clientIdConfigured ? "state-ready" : "state-error"}`}>
                {status.clientIdConfigured ? "Client ID configurado" : "Falta el Client ID"}
              </span>
              <h2>Conecta tu cuenta de Microsoft</h2>
              <p className="muted">
                {status.clientIdConfigured
                  ? "Pulsa “Iniciar sesión”, abre la página de Microsoft e introduce el código que aparecerá aquí."
                  : "Antes de iniciar sesión, configura el Application (client) ID de tu app pública de Microsoft Entra en Configuración → Cuenta Microsoft."}
              </p>
              <div className="inline-actions">
                <button
                  type="button"
                  className="primary-button"
                  onClick={() => void startLogin()}
                  disabled={busy || !status.clientIdConfigured}
                >
                  {busy ? <Loader2 size={16} className="spin" /> : <LogIn size={17} />}
                  Iniciar sesión
                </button>
                {!status.clientIdConfigured && (
                  <button type="button" className="secondary-button" onClick={onOpenSettings}>
                    <KeyRound size={16} /> Configurar Client ID
                  </button>
                )}
              </div>
            </div>
          </div>

          {device && (
            <div className="device-flow">
              <div className="device-code">
                <span>Código de dispositivo</span>
                <strong>{device.userCode}</strong>
                <button type="button" className="small-button" onClick={() => void copyCode()}>
                  <ClipboardCopy size={14} /> {copied ? "Copiado" : "Copiar"}
                </button>
              </div>
              <div className="device-instructions">
                <p>{device.message || "Abre la página de Microsoft e introduce el código."}</p>
                <button
                  type="button"
                  className="primary-button"
                  onClick={() => void openExternal(device.verificationUri)}
                >
                  <ExternalLink size={16} /> Abrir página de Microsoft
                </button>
                {waiting && (
                  <span className="waiting-line">
                    <Loader2 size={15} className="spin" /> Esperando confirmación…
                  </span>
                )}
                <small className="muted">El código caduca en {Math.round(device.expiresIn / 60)} minutos.</small>
              </div>
            </div>
          )}
        </section>
      )}

      <section className="panel security-panel">
        <header className="panel-header">
          <div>
            <h2>
              <ShieldCheck size={18} /> Cómo protege RustCraft tu cuenta
            </h2>
            <p>Sin autenticación offline, sin contraseñas almacenadas y sin tokens en el ejecutable</p>
          </div>
        </header>
        <ul className="security-list">
          <li>El flujo OAuth lo gestiona Microsoft; el launcher solo recibe un token temporal.</li>
          <li>El refresh token se guarda en el Administrador de credenciales de Windows (API keyring).</li>
          <li>El token de Minecraft se mantiene en memoria y se renueva antes de caducar.</li>
          <li>La autenticación offline y las cuentas pirata no están soportadas por diseño.</li>
        </ul>
      </section>
    </div>
  );
}
