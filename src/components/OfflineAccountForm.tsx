import { useState, type FormEvent } from "react";
import { Loader2, UserPlus } from "lucide-react";
import { api, errorMessage } from "../lib/api";
import { USERNAME_MAX, validateUsername } from "../lib/accounts";
import { useLauncher } from "../state/LauncherContext";

interface OfflineAccountFormProps {
  submitLabel?: string;
  autoFocus?: boolean;
  onCreated?: () => void;
}

/** Crea una cuenta No Premium. La validación definitiva la hace Rust. */
export function OfflineAccountForm({
  submitLabel = "Crear cuenta No Premium",
  autoFocus,
  onCreated,
}: OfflineAccountFormProps) {
  const { setAccounts, notify } = useLauncher();
  const [username, setUsername] = useState("");
  const [touched, setTouched] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const hint = validateUsername(username);

  async function submit(event: FormEvent) {
    event.preventDefault();
    setTouched(true);
    setError(null);
    if (hint) return;
    setBusy(true);
    try {
      const state = await api.addOfflineAccount(username);
      setAccounts(state);
      notify(`Cuenta No Premium “${username.trim()}” creada y seleccionada.`, "success");
      setUsername("");
      setTouched(false);
      onCreated?.();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  const shown = error ?? (touched ? hint : null);

  return (
    <form className="offline-form" onSubmit={(event) => void submit(event)} noValidate>
      <label className="field">
        <span>Nombre de usuario</span>
        <input
          value={username}
          maxLength={USERNAME_MAX + 8}
          autoFocus={autoFocus}
          autoComplete="off"
          spellCheck={false}
          placeholder="Ej. Steve_01"
          aria-invalid={Boolean(shown)}
          onChange={(event) => {
            setUsername(event.target.value);
            setError(null);
          }}
        />
      </label>
      <small className={shown ? "field-error" : "muted"}>
        {shown ?? "3 a 16 caracteres: letras, números y guion bajo (_)."}
      </small>
      <button type="submit" className="secondary-button wide-button" disabled={busy}>
        {busy ? <Loader2 size={16} className="spin" /> : <UserPlus size={16} />}
        {submitLabel}
      </button>
    </form>
  );
}
