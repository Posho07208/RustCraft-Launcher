use crate::error::{AppError, AppResult};

const SERVICE: &str = "com.rustcraft.launcher";
const GITHUB_TOKEN: &str = "github-token";
const MS_REFRESH_TOKEN: &str = "microsoft-refresh-token";

fn entry(name: &str) -> AppResult<keyring::Entry> {
    keyring::Entry::new(SERVICE, name).map_err(AppError::from)
}

pub fn set_github_token(token: &str) -> AppResult<()> {
    entry(GITHUB_TOKEN)?.set_password(token)?;
    Ok(())
}

pub fn get_github_token() -> AppResult<Option<String>> {
    match entry(GITHUB_TOKEN)?.get_password() {
        Ok(value) if !value.is_empty() => Ok(Some(value)),
        Ok(_) => Ok(None),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(error) => Err(AppError::from(error)),
    }
}

pub fn delete_github_token() -> AppResult<()> {
    match entry(GITHUB_TOKEN)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(AppError::from(error)),
    }
}

/// Nombre de la entrada del almacén seguro para el refresh token de una cuenta.
fn account_token_name(account_id: &str) -> String {
    format!("{MS_REFRESH_TOKEN}:{account_id}")
}

pub fn set_refresh_token(account_id: &str, token: &str) -> AppResult<()> {
    entry(&account_token_name(account_id))?.set_password(token)?;
    Ok(())
}

pub fn get_refresh_token(account_id: &str) -> AppResult<Option<String>> {
    read_entry(&account_token_name(account_id))
}

pub fn delete_refresh_token(account_id: &str) -> AppResult<()> {
    delete_entry(&account_token_name(account_id))
}

/// Token de la versión anterior del launcher (una sola sesión global).
/// Solo se usa para migrarlo a la entrada por cuenta.
pub fn get_legacy_refresh_token() -> AppResult<Option<String>> {
    read_entry(MS_REFRESH_TOKEN)
}

pub fn delete_legacy_refresh_token() -> AppResult<()> {
    delete_entry(MS_REFRESH_TOKEN)
}

fn read_entry(name: &str) -> AppResult<Option<String>> {
    match entry(name)?.get_password() {
        Ok(value) if !value.is_empty() => Ok(Some(value)),
        Ok(_) => Ok(None),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(error) => Err(AppError::from(error)),
    }
}

fn delete_entry(name: &str) -> AppResult<()> {
    match entry(name)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(AppError::from(error)),
    }
}
