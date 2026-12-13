//! Administrador unificado de cuentas: Microsoft (Premium) y locales (No Premium).
//!
//! * Las cuentas se guardan en `config.json` **sin secretos**.
//! * Los refresh tokens de Microsoft se guardan por cuenta en el almacén seguro del sistema.
//! * Las cuentas No Premium solo tienen nombre y UUID offline; no hay contraseña ni token.
//! * El motor de lanzamiento recibe una `LaunchIdentity` y no sabe de qué tipo es la cuenta.

use crate::auth;
use crate::error::{AppError, AppResult};
use crate::models::{
    AccountKind, AccountSession, AccountView, AccountsState, StoredAccount,
};
use crate::permissions::{self, Capability};
use crate::secrets;
use crate::state::AppState;
use md5::{Digest, Md5};

pub const MIN_USERNAME_LEN: usize = 3;
pub const MAX_USERNAME_LEN: usize = 16;
/// Máximo de cuentas guardadas (evita crecimiento ilimitado del config).
const MAX_ACCOUNTS: usize = 30;

/// Datos de sesión que se inyectan al motor de lanzamiento.
#[derive(Debug, Clone)]
pub struct LaunchIdentity {
    pub kind: AccountKind,
    pub name: String,
    /// UUID sin guiones.
    pub uuid: String,
    pub access_token: String,
    /// Valor de `--userType`: `msa` (Microsoft) o `legacy` (offline).
    pub user_type: &'static str,
    pub xuid: Option<String>,
}

// ---------------------------------------------------------------------------
// Nombres y UUID offline
// ---------------------------------------------------------------------------

/// Valida un nombre de jugador de Minecraft: 3-16 caracteres ASCII alfanuméricos o `_`.
pub fn validate_username(raw: &str) -> AppResult<String> {
    let name = raw.trim();
    if name.is_empty() {
        return Err(AppError::validation("Escribe un nombre de usuario."));
    }
    let len = name.chars().count();
    if len < MIN_USERNAME_LEN || len > MAX_USERNAME_LEN {
        return Err(AppError::validation(format!(
            "El nombre debe tener entre {MIN_USERNAME_LEN} y {MAX_USERNAME_LEN} caracteres."
        )));
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(AppError::validation(
            "Usa solo letras (sin tildes ni ñ), números y guion bajo (_). Sin espacios.",
        ));
    }
    Ok(name.to_string())
}

/// UUID offline estándar de Minecraft: equivale a
/// `UUID.nameUUIDFromBytes(("OfflinePlayer:" + nombre).getBytes(UTF_8))` de Java,
/// es decir, MD5 de la cadena con los bits de versión (3) y variante (RFC 4122).
/// Se devuelve sin guiones, en minúsculas.
pub fn offline_uuid(username: &str) -> String {
    let mut hasher = Md5::new();
    hasher.update(format!("OfflinePlayer:{username}").as_bytes());
    let mut bytes: [u8; 16] = hasher.finalize().into();
    bytes[6] = (bytes[6] & 0x0f) | 0x30;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    hex::encode(bytes)
}

// ---------------------------------------------------------------------------
// Estado para la interfaz
// ---------------------------------------------------------------------------

pub async fn list(state: &AppState) -> AccountsState {
    list_with_notice(state, None).await
}

async fn list_with_notice(state: &AppState, notice: Option<String>) -> AccountsState {
    let config = state.config().await;
    let sessions = state.auth.read().await;
    let now = chrono::Utc::now();
    let accounts = config
        .accounts
        .iter()
        .map(|stored| {
            let status = match stored.kind {
                AccountKind::Offline => "local",
                AccountKind::Microsoft => {
                    let live = sessions
                        .get(&stored.id)
                        .map(|s| s.expires_at > now)
                        .unwrap_or(false);
                    if live {
                        "verified"
                    } else if secrets::get_refresh_token(&stored.id)
                        .ok()
                        .flatten()
                        .is_some()
                    {
                        "stored"
                    } else {
                        "signed-out"
                    }
                }
            };
            AccountView {
                id: stored.id.clone(),
                name: stored.name.clone(),
                kind: stored.kind,
                skin_url: stored.skin_url.clone(),
                added_at: stored.added_at.clone(),
                active: config.active_account.as_deref() == Some(stored.id.as_str()),
                status: status.into(),
            }
        })
        .collect();
    let active = active_stored(&config.accounts, config.active_account.as_deref());
    AccountsState {
        accounts,
        active_id: config.active_account.clone(),
        capabilities: permissions::capabilities_for(active),
        client_id_configured: !config.auth.client_id.trim().is_empty(),
        notice,
    }
}

fn active_stored<'a>(
    accounts: &'a [StoredAccount],
    active: Option<&str>,
) -> Option<&'a StoredAccount> {
    let id = active?;
    accounts.iter().find(|a| a.id == id)
}

// ---------------------------------------------------------------------------
// Operaciones sobre cuentas
// ---------------------------------------------------------------------------

/// Crea una cuenta No Premium local y la deja como cuenta activa.
pub async fn add_offline(state: &AppState, username: &str) -> AppResult<AccountsState> {
    let name = validate_username(username)?;
    let id = offline_uuid(&name);
    let config = state.config().await;
    if config.accounts.len() >= MAX_ACCOUNTS {
        return Err(AppError::validation(format!(
            "Has alcanzado el máximo de {MAX_ACCOUNTS} cuentas. Elimina alguna para añadir otra."
        )));
    }
    ensure_name_free(&config.accounts, &name, None)?;
    let stored = StoredAccount {
        id: id.clone(),
        name,
        kind: AccountKind::Offline,
        skin_url: None,
        added_at: crate::util::now_rfc3339(),
    };
    state
        .mutate_config(|c| {
            c.accounts.push(stored);
            c.active_account = Some(id);
        })
        .await?;
    Ok(list(state).await)
}

/// Cambia el nombre de una cuenta No Premium. El UUID offline depende del nombre,
/// por lo que cambia con él (los mundos en un jugador conservan los datos del
/// jugador anterior bajo el UUID viejo; la interfaz lo advierte).
pub async fn rename_offline(
    state: &AppState,
    account_id: &str,
    username: &str,
) -> AppResult<AccountsState> {
    let name = validate_username(username)?;
    let config = state.config().await;
    let current = config
        .accounts
        .iter()
        .find(|a| a.id == account_id)
        .ok_or_else(|| AppError::NotFound("la cuenta indicada".into()))?;
    if current.kind != AccountKind::Offline {
        return Err(AppError::validation(
            "Solo se puede renombrar una cuenta No Premium. El nombre de una cuenta Microsoft lo define Minecraft.",
        ));
    }
    ensure_name_free(&config.accounts, &name, Some(account_id))?;
    let new_id = offline_uuid(&name);
    if new_id != account_id && config.accounts.iter().any(|a| a.id == new_id) {
        return Err(AppError::validation("Ya existe una cuenta con ese nombre."));
    }
    let old_id = account_id.to_string();
    state
        .mutate_config(|c| {
            if let Some(account) = c.accounts.iter_mut().find(|a| a.id == old_id) {
                account.name = name.clone();
                account.id = new_id.clone();
            }
            if c.active_account.as_deref() == Some(old_id.as_str()) {
                c.active_account = Some(new_id.clone());
            }
        })
        .await?;
    Ok(list(state).await)
}

fn ensure_name_free(
    accounts: &[StoredAccount],
    name: &str,
    except_id: Option<&str>,
) -> AppResult<()> {
    let taken = accounts.iter().any(|a| {
        a.kind == AccountKind::Offline
            && Some(a.id.as_str()) != except_id
            && a.name.eq_ignore_ascii_case(name)
    });
    if taken {
        return Err(AppError::validation(
            "Ya tienes una cuenta No Premium con ese nombre.",
        ));
    }
    Ok(())
}

/// Cambia la cuenta activa. Para cuentas Microsoft intenta renovar la sesión;
/// si no es posible, la cuenta queda seleccionada y se avisa al usuario.
pub async fn set_active(state: &AppState, account_id: &str) -> AppResult<AccountsState> {
    let config = state.config().await;
    let stored = config
        .accounts
        .iter()
        .find(|a| a.id == account_id)
        .cloned()
        .ok_or_else(|| AppError::NotFound("la cuenta indicada".into()))?;
    let id = account_id.to_string();
    state
        .mutate_config(|c| c.active_account = Some(id))
        .await?;

    let mut notice = None;
    if stored.kind == AccountKind::Microsoft {
        match auth::ensure_session(state, &stored.id).await {
            Ok(_) => {}
            Err(error) => notice = Some(error.to_string()),
        }
    }
    Ok(list_with_notice(state, notice).await)
}

/// Elimina una cuenta (en Microsoft equivale a cerrar sesión: se borra su token del
/// almacén seguro). Si era la activa, pasa a otra cuenta guardada. No toca perfiles,
/// instancias ni mundos.
pub async fn remove(state: &AppState, account_id: &str) -> AppResult<AccountsState> {
    let config = state.config().await;
    let stored = config
        .accounts
        .iter()
        .find(|a| a.id == account_id)
        .cloned()
        .ok_or_else(|| AppError::NotFound("la cuenta indicada".into()))?;
    if stored.kind == AccountKind::Microsoft {
        auth::logout(state, &stored.id).await?;
    }
    let id = stored.id.clone();
    state
        .mutate_config(|c| {
            c.accounts.retain(|a| a.id != id);
            if c.active_account.as_deref() == Some(id.as_str()) {
                c.active_account = c.accounts.first().map(|a| a.id.clone());
            }
        })
        .await?;
    Ok(list(state).await)
}

/// Registra (o actualiza) una cuenta Microsoft tras autenticarse correctamente.
/// `activate` la deja como cuenta activa.
pub async fn upsert_microsoft(
    state: &AppState,
    session: &AccountSession,
    activate: bool,
) -> AppResult<()> {
    let account = session.account.clone();
    let config = state.config().await;
    if !config.accounts.iter().any(|a| a.id == account.id) && config.accounts.len() >= MAX_ACCOUNTS {
        return Err(AppError::validation(format!(
            "Has alcanzado el máximo de {MAX_ACCOUNTS} cuentas. Elimina alguna para añadir otra."
        )));
    }
    state
        .mutate_config(|c| {
            if let Some(existing) = c.accounts.iter_mut().find(|a| a.id == account.id) {
                existing.name = account.name.clone();
                existing.skin_url = account.skin_url.clone();
                existing.kind = AccountKind::Microsoft;
            } else {
                c.accounts.push(StoredAccount {
                    id: account.id.clone(),
                    name: account.name.clone(),
                    kind: AccountKind::Microsoft,
                    skin_url: account.skin_url.clone(),
                    added_at: crate::util::now_rfc3339(),
                });
            }
            if activate || c.active_account.is_none() {
                c.active_account = Some(account.id.clone());
            }
        })
        .await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Identidad de lanzamiento (único punto donde se decide con qué cuenta se juega)
// ---------------------------------------------------------------------------

pub async fn launch_identity(state: &AppState) -> AppResult<LaunchIdentity> {
    let config = state.config().await;
    let active = active_stored(&config.accounts, config.active_account.as_deref()).cloned();
    permissions::require(active.as_ref(), Capability::Play)?;
    let stored = active.expect("`require` garantiza que hay una cuenta activa");

    match stored.kind {
        AccountKind::Offline => {
            // Defensa en profundidad: el nombre se revalida aunque venga del config.
            let name = validate_username(&stored.name)?;
            Ok(LaunchIdentity {
                kind: AccountKind::Offline,
                uuid: offline_uuid(&name),
                name,
                access_token: "0".into(),
                user_type: "legacy",
                xuid: None,
            })
        }
        AccountKind::Microsoft => {
            // Renueva el token si hace falta y vuelve a confirmar que la cuenta
            // tiene perfil de Minecraft: Java Edition. Si falla, NO se lanza.
            let session = auth::ensure_session(state, &stored.id).await?;
            Ok(LaunchIdentity {
                kind: AccountKind::Microsoft,
                name: session.account.name.clone(),
                uuid: session.account.id.replace('-', ""),
                access_token: session.access_token.clone(),
                user_type: "msa",
                xuid: session.xuid.clone(),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nombres_validos() {
        for ok in ["Steve", "Alex_01", "abc", "A_B_C_D_E_F_G_H_"] {
            assert!(validate_username(ok).is_ok(), "{ok} debería ser válido");
        }
        assert_eq!(validate_username("  Steve  ").unwrap(), "Steve");
    }

    #[test]
    fn nombres_invalidos() {
        for bad in [
            "",
            "   ",
            "ab",
            "ABCDEFGHIJKLMNOPQ",
            "con espacio",
            "ñandú",
            "pe-pe",
            "name!",
            "日本語です",
        ] {
            assert!(validate_username(bad).is_err(), "{bad:?} debería rechazarse");
        }
    }

    // Valores de referencia calculados de forma independiente con Python:
    //   h = bytearray(hashlib.md5(b"OfflinePlayer:<nombre>").digest())
    //   h[6] = (h[6] & 0x0f) | 0x30; h[8] = (h[8] & 0x3f) | 0x80
    #[test]
    fn uuid_offline_coincide_con_referencia() {
        assert_eq!(offline_uuid("Notch"), "b50ad385829d3141a2167e7d7539ba7f");
        assert_eq!(offline_uuid("Steve"), "5627dd98e6be3c21b8a8e92344183641");
    }

    #[test]
    fn uuid_offline_tiene_version_3_y_variante_rfc4122() {
        let id = offline_uuid("Jugador_1");
        assert_eq!(id.len(), 32);
        assert_eq!(&id[12..13], "3");
        assert!(matches!(&id[16..17], "8" | "9" | "a" | "b"));
        assert_eq!(id, offline_uuid("Jugador_1"));
        assert_ne!(id, offline_uuid("jugador_1"));
    }
}
