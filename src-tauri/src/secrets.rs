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

pub fn set_refresh_token(token: &str) -> AppResult<()> {
    entry(MS_REFRESH_TOKEN)?.set_password(token)?;
    Ok(())
}

pub fn get_refresh_token() -> AppResult<Option<String>> {
    match entry(MS_REFRESH_TOKEN)?.get_password() {
        Ok(value) if !value.is_empty() => Ok(Some(value)),
        Ok(_) => Ok(None),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(error) => Err(AppError::from(error)),
    }
}

pub fn delete_refresh_token() -> AppResult<()> {
    match entry(MS_REFRESH_TOKEN)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(AppError::from(error)),
    }
}
