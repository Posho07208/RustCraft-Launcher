import { useEffect, useRef, useState } from "react";
import { ClipboardCopy, ExternalLink, KeyRound, Loader2, LogIn } from "lucide-react";
import { api, errorMessage, openExternal } from "../lib/api";
import type { DeviceCode } from "../lib/types";
import { isGuid } from "../lib/accounts";
import { useLauncher } from "../state/LauncherContext";

interface MicrosoftLoginProps {
  label?: string;
  onFinished?: () => void;
}

/**
 * Flujo oficial de Microsoft (código de dispositivo). RustCraft nunca ve la contraseña.
 * Si falta el Application (client) ID de Microsoft Entra, permite guardarlo aquí mismo.
 */
export function MicrosoftLogin({ label = "Iniciar sesión con Microsoft", onFinished }: MicrosoftLoginProps) {
  const { config, accounts, applyConfig, setAccounts, notify } = useLauncher();
  const configured = accounts?.clientIdConfigured ?? false;
  const [clientId, setClientId] = useState(config?.auth.clientId ?? "");
  const [tenant, setTenant] = useState(config?.auth.tenant || "consumers");
  const [device, setDevice] = useState<DeviceCode | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const mounted = useRef(true);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  async function saveClientId() {
    if (!config) return;
    if (!isGuid(clientId)) {
      setError("El Application (client) ID debe ser un GUID, por ejemplo 00000000-0000-0000-0000-000000000000.");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const saved = await api.saveConfig({
        ...config,
        auth: { ...config.auth, clientId: clientId.trim(), tenant: tenant.trim() || "consumers" },
      });
      applyConfig(saved);
      setAccounts(await api.accounts());
      notify("Client ID de Microsoft guardado.", "success");
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  async function start() {
    setBusy(true);
    setError(null);
    setDevice(null);
    try {
      const code = await api.authStart();
      setDevice(code);
      void openExternal(code.verificationUri).catch(() => undefined);
      // Se usan solo funciones estables del contexto: si el usuario cierra el diálogo
      // mientras espera, la cuenta se guarda igualmente y la lista se actualiza.
      api
        .authComplete(code.deviceCode)
        .then((state) => {
          setAccounts(state);
          const active = state.accounts.find((item) => item.id === state.activeId);
          notify(`Sesión iniciada como ${active?.name ?? "tu cuenta"}. Licencia de Minecraft Java verificada.`, "success");
          if (mounted.current) setDevice(null);
          onFinished?.();
        })
        .catch((err) => {
          if (mounted.current) setError(errorMessage(err));
          else notify(errorMessage(err), "error");
          if (mounted.current) setDevice(null);
        })
        .finally(() => {
          if (mounted.current) setBusy(false);
        });
    } catch (err) {
      setError(errorMessage(err));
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
    <div className="ms-login">
      {!configured && (
        <div className="client-id-box">
          <p className="muted small">
            Para iniciar sesión necesitas el <strong>Application (client) ID</strong> de tu app pública de
            Microsoft Entra (consulta docs/AUTH.md). Se guarda en la configuración del launcher; no es un secreto.
          </p>
          <label className="field">
            <span>Application (client) ID</span>
            <input
              value={clientId}
              placeholder="00000000-0000-0000-0000-000000000000"
              spellCheck={false}
              onChange={(event) => {
                setClientId(event.target.value);
                setError(null);
              }}
            />
          </label>
          <label className="field">
            <span>Tenant</span>
            <select value={tenant} onChange={(event) => setTenant(event.target.value)}>
              <option value="consumers">consumers (cuentas personales)</option>
              <option value="common">common (personales y de organización)</option>
              <option value="organizations">organizations</option>
            </select>
          </label>
          <button type="button" className="secondary-button wide-button" onClick={() => void saveClientId()} disabled={busy}>
            {busy ? <Loader2 size={16} className="spin" /> : <KeyRound size={16} />}
            Guardar Client ID
          </button>
        </div>
      )}

      {configured && !device && (
        <button type="button" className="primary-button wide-button" onClick={() => void start()} disabled={busy}>
          {busy ? <Loader2 size={16} className="spin" /> : <LogIn size={17} />}
          {label}
        </button>
      )}

      {device && (
        <div className="device-flow compact-flow">
          <div className="device-code">
            <span>Código de dispositivo</span>
            <strong>{device.userCode}</strong>
            <button type="button" className="small-button" onClick={() => void copyCode()}>
              <ClipboardCopy size={14} /> {copied ? "Copiado" : "Copiar"}
            </button>
          </div>
          <div className="device-instructions">
            <p>{device.message || "Abre la página de Microsoft e introduce el código."}</p>
            <button type="button" className="secondary-button" onClick={() => void openExternal(device.verificationUri)}>
              <ExternalLink size={16} /> Abrir página de Microsoft
            </button>
            <span className="waiting-line">
              <Loader2 size={15} className="spin" /> Esperando confirmación…
            </span>
            <small className="muted">El código caduca en {Math.round(device.expiresIn / 60)} minutos.</small>
          </div>
        </div>
      )}

      {error && <div className="inline-error">{error}</div>}
    </div>
  );
}
