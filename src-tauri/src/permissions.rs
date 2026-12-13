//! Sistema centralizado de permisos.
//!
//! Toda la decisión de "qué puede hacer la cuenta activa" vive aquí, en Rust.
//! La interfaz solo representa el resultado (`Capabilities`); aunque un botón se
//! mostrara por error, el comando de Rust vuelve a comprobar con `require`.

use crate::error::{AppError, AppResult};
use crate::models::{AccountKind, Capabilities, StoredAccount};

/// Hoy solo `Play` depende de la cuenta; el resto está siempre permitido, pero se mantienen
/// aquí para que cualquier restricción futura se defina en un único lugar.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Capability {
    Browse,
    Install,
    Download,
    Manage,
    Play,
}

pub const NO_ACCOUNT_MESSAGE: &str = "Para jugar necesitas una cuenta activa. Inicia sesión con una cuenta de Microsoft que tenga Minecraft: Java Edition (Premium) o crea una cuenta No Premium en Perfil.";

/// Calcula las capacidades de la cuenta activa (o de la ausencia de cuenta).
///
/// Explorar, descargar, instalar y administrar están permitidos siempre: no
/// dependen de la identidad. Jugar exige una cuenta activa; en las cuentas
/// Microsoft la licencia se verifica además al lanzar (ver `accounts::launch_identity`).
pub fn capabilities_for(active: Option<&StoredAccount>) -> Capabilities {
    let play_blocked_reason = match active {
        None => Some(NO_ACCOUNT_MESSAGE.to_string()),
        Some(_) => None,
    };
    Capabilities {
        browse: true,
        install: true,
        download: true,
        manage: true,
        play: active.is_some(),
        play_blocked_reason,
    }
}

/// Comprueba una capacidad concreta y devuelve un error legible si no se cumple.
pub fn require(active: Option<&StoredAccount>, capability: Capability) -> AppResult<()> {
    match capability {
        Capability::Browse | Capability::Install | Capability::Download | Capability::Manage => {
            Ok(())
        }
        Capability::Play => match active {
            Some(_) => Ok(()),
            None => Err(AppError::Auth(NO_ACCOUNT_MESSAGE.into())),
        },
    }
}

/// Texto de tipo de cuenta para registros (nunca incluye datos sensibles).
pub fn kind_label(kind: AccountKind) -> &'static str {
    match kind {
        AccountKind::Microsoft => "Premium (Microsoft)",
        AccountKind::Offline => "No Premium (local)",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(kind: AccountKind) -> StoredAccount {
        StoredAccount {
            id: "abc".into(),
            name: "Steve".into(),
            kind,
            skin_url: None,
            added_at: String::new(),
        }
    }

    #[test]
    fn sin_cuenta_se_puede_gestionar_pero_no_jugar() {
        let caps = capabilities_for(None);
        assert!(caps.browse && caps.install && caps.download && caps.manage);
        assert!(!caps.play);
        assert!(caps.play_blocked_reason.is_some());
        assert!(require(None, Capability::Play).is_err());
        assert!(require(None, Capability::Install).is_ok());
    }

    #[test]
    fn ambos_tipos_de_cuenta_pueden_jugar() {
        for kind in [AccountKind::Microsoft, AccountKind::Offline] {
            let a = account(kind);
            assert!(capabilities_for(Some(&a)).play);
            assert!(require(Some(&a), Capability::Play).is_ok());
        }
    }
}
