import type { AccountKind, AccountStatus } from "./types";

export const USERNAME_MIN = 3;
export const USERNAME_MAX = 16;

/**
 * Validación solo de cortesía para dar respuesta inmediata al escribir.
 * La validación real y definitiva se hace en Rust (`accounts::validate_username`).
 */
export function validateUsername(raw: string): string | null {
  const name = raw.trim();
  if (!name) return "Escribe un nombre de usuario.";
  if (name.length < USERNAME_MIN || name.length > USERNAME_MAX) {
    return `El nombre debe tener entre ${USERNAME_MIN} y ${USERNAME_MAX} caracteres.`;
  }
  if (!/^[A-Za-z0-9_]+$/.test(name)) {
    return "Usa solo letras (sin tildes ni ñ), números y guion bajo (_). Sin espacios.";
  }
  return null;
}

/** UUID sin guiones → formato 8-4-4-4-12. */
export function formatUuid(id: string): string {
  const clean = id.replace(/-/g, "");
  if (clean.length !== 32) return id;
  return `${clean.slice(0, 8)}-${clean.slice(8, 12)}-${clean.slice(12, 16)}-${clean.slice(16, 20)}-${clean.slice(20)}`;
}

export function kindLabel(kind: AccountKind): string {
  return kind === "microsoft" ? "PREMIUM" : "NO PREMIUM";
}

export function statusLabel(kind: AccountKind, status: AccountStatus): string {
  if (kind === "offline") return "Cuenta local (sin licencia)";
  switch (status) {
    case "verified":
      return "Premium verificado";
    case "stored":
      return "Sesión guardada · se verifica al jugar";
    case "signed-out":
      return "Sesión caducada · vuelve a iniciar sesión";
    default:
      return "Microsoft";
  }
}

const GUID = /^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$/;
export function isGuid(value: string): boolean {
  return GUID.test(value.trim());
}
