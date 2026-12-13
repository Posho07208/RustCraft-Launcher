use serde::Serialize;
use std::fmt;

/// Error de dominio que se serializa como texto seguro para el frontend.
/// Nunca debe contener tokens, cookies ni rutas de credenciales.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{0}")]
    Message(String),

    #[error("Error de archivo: {0}")]
    Io(#[from] std::io::Error),

    #[error("Error de red: {0}")]
    Network(String),

    #[error("Respuesta inválida del servidor: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Archivo ZIP inválido: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("Error de autenticación: {0}")]
    Auth(String),

    #[error("Error de GitHub: {0}")]
    Github(String),

    #[error("Operación cancelada")]
    Cancelled,

    #[error("No se encontró: {0}")]
    NotFound(String),

    #[error("Entrada no válida: {0}")]
    Validation(String),
}

pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    pub fn msg(message: impl Into<String>) -> Self {
        Self::Message(message.into())
    }

    pub fn validation(message: impl Into<String>) -> Self {
        Self::Validation(message.into())
    }
}

impl From<reqwest::Error> for AppError {
    fn from(value: reqwest::Error) -> Self {
        // `without_url` evita filtrar URLs firmadas en los mensajes de error.
        Self::Network(value.without_url().to_string())
    }
}

impl From<url::ParseError> for AppError {
    fn from(value: url::ParseError) -> Self {
        Self::Validation(format!("URL inválida: {value}"))
    }
}

impl From<semver::Error> for AppError {
    fn from(value: semver::Error) -> Self {
        Self::Validation(format!("Versión inválida: {value}"))
    }
}

impl From<keyring::Error> for AppError {
    fn from(value: keyring::Error) -> Self {
        Self::Auth(format!("No se pudo acceder al almacén seguro de credenciales: {value}"))
    }
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

impl From<String> for AppError {
    fn from(value: String) -> Self {
        Self::Message(value)
    }
}

impl From<&str> for AppError {
    fn from(value: &str) -> Self {
        Self::Message(value.to_string())
    }
}

/// Permite construir errores con `format!` sin perder el tipo.
pub fn err<T>(message: impl fmt::Display) -> AppResult<T> {
    Err(AppError::Message(message.to_string()))
}

/// Extiende `Option` con un mensaje de error legible.
pub trait OptionExt<T> {
    fn or_err(self, message: impl Into<String>) -> AppResult<T>;
}

impl<T> OptionExt<T> for Option<T> {
    fn or_err(self, message: impl Into<String>) -> AppResult<T> {
        self.ok_or_else(|| AppError::Message(message.into()))
    }
}
