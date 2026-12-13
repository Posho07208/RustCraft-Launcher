use crate::error::{AppError, AppResult};
use crate::models::{Account, AccountSession, AuthStatus, DeviceCode};
use crate::secrets;
use crate::state::AppState;
use crate::util::USER_AGENT;
use serde::Deserialize;
use std::time::Duration;
use tokio::time::sleep;

const SCOPE: &str = "XboxLive.signin offline_access";
const DEVICE_CODE_GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";

#[derive(Debug, Deserialize)]
struct DeviceCodeResponse {
    device_code: String,
    user_code: String,
    verification_uri: String,
    expires_in: u64,
    interval: u64,
    message: String,
}

#[derive(Debug, Deserialize, Default)]
struct TokenResponse {
    #[serde(default)]
    access_token: String,
    #[serde(default)]
    refresh_token: String,
    #[serde(default)]
    expires_in: u64,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    error_description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct XblResponse {
    #[serde(rename = "Token")]
    token: String,
    #[serde(rename = "DisplayClaims")]
    display_claims: DisplayClaims,
}

#[derive(Debug, Deserialize)]
struct DisplayClaims {
    xui: Vec<Xui>,
}

#[derive(Debug, Deserialize, Default)]
struct Xui {
    #[serde(default)]
    uhs: String,
    #[serde(default)]
    xid: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MinecraftTokenResponse {
    access_token: String,
    expires_in: u64,
}

#[derive(Debug, Deserialize)]
struct MinecraftProfile {
    id: String,
    name: String,
    #[serde(default)]
    skins: Vec<MinecraftSkin>,
}

#[derive(Debug, Deserialize)]
struct MinecraftSkin {
    #[serde(default)]
    url: String,
    #[serde(default)]
    state: String,
}

fn tenant_base(state_config: &crate::models::AppConfig) -> String {
    let tenant = state_config.auth.tenant.trim();
    let tenant = if tenant.is_empty() { "consumers" } else { tenant };
    format!("https://login.microsoftonline.com/{tenant}/oauth2/v2.0")
}

fn require_client_id(state_config: &crate::models::AppConfig) -> AppResult<String> {
    let client_id = state_config.auth.client_id.trim().to_string();
    if client_id.is_empty() {
        return Err(AppError::Auth(
            "Falta el Application (client) ID de Microsoft Entra. Configúralo en Ajustes → Cuenta y consulta docs/AUTH.md."
                .into(),
        ));
    }
    Ok(client_id)
}

pub async fn status(state: &AppState) -> AuthStatus {
    let config = state.config().await;
    let account = state.account().await;
    let stored = secrets::get_refresh_token().ok().flatten().is_some();
    AuthStatus {
        connected: account.is_some(),
        account,
        client_id_configured: !config.auth.client_id.trim().is_empty(),
        has_stored_session: stored,
    }
}

pub async fn start_device_flow(state: &AppState) -> AppResult<DeviceCode> {
    let config = state.config().await;
    let client_id = require_client_id(&config)?;
    let base = tenant_base(&config);
    let response = state
        .http
        .post(format!("{base}/devicecode"))
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .form(&[("client_id", client_id.as_str()), ("scope", SCOPE)])
        .send()
        .await?;
    if !response.status().is_success() {
        let text = response.text().await.unwrap_or_default();
        return Err(AppError::Auth(format!(
            "Microsoft rechazó la solicitud de inicio de sesión: {}",
            safe_endpoint_error(&text)
        )));
    }
    let device: DeviceCodeResponse = response.json().await?;
    let result = DeviceCode {
        device_code: device.device_code.clone(),
        user_code: device.user_code,
        verification_uri: device.verification_uri,
        expires_in: device.expires_in,
        interval: device.interval.max(2),
        message: device.message,
    };
    *state.device_flow.lock() = Some(result.clone());
    Ok(result)
}

pub async fn complete_device_flow(state: &AppState, device_code: &str) -> AppResult<Account> {
    let config = state.config().await;
    let client_id = require_client_id(&config)?;
    let base = tenant_base(&config);
    let started = std::time::Instant::now();
    let mut interval = 5u64;
    let timeout = 20 * 60u64;

    loop {
        if started.elapsed().as_secs() > timeout {
            return Err(AppError::Auth(
                "El código de inicio de sesión expiró. Genera uno nuevo.".into(),
            ));
        }
        let response = state
            .http
            .post(format!("{base}/token"))
            .header(reqwest::header::USER_AGENT, USER_AGENT)
            .form(&[
                ("client_id", client_id.as_str()),
                ("grant_type", DEVICE_CODE_GRANT),
                ("device_code", device_code),
            ])
            .send()
            .await?;
        let status = response.status();
        let token: TokenResponse = response.json().await.unwrap_or_default();
        if status.is_success() && !token.access_token.is_empty() {
            if !token.refresh_token.is_empty() {
                secrets::set_refresh_token(&token.refresh_token)?;
            }
            let session = minecraft_chain(state, &token.access_token).await?;
            let account = session.account.clone();
            *state.auth.write().await = Some(session);
            *state.device_flow.lock() = None;
            return Ok(account);
        }
        match token.error.as_deref() {
            Some("authorization_pending") => {}
            Some("slow_down") => interval += 5,
            Some("expired_token") => {
                return Err(AppError::Auth(
                    "El código de inicio de sesión expiró. Genera uno nuevo.".into(),
                ))
            }
            Some("authorization_declined") | Some("access_denied") => {
                return Err(AppError::Auth(
                    "El inicio de sesión fue cancelado en la página de Microsoft.".into(),
                ))
            }
            Some(other) => {
                return Err(AppError::Auth(format!(
                    "Microsoft devolvió el error {other}: {}",
                    token.error_description.unwrap_or_default()
                )))
            }
            None => {
                return Err(AppError::Auth(
                    "Respuesta inesperada de Microsoft al completar el inicio de sesión.".into(),
                ))
            }
        }
        sleep(Duration::from_secs(interval)).await;
    }
}

async fn minecraft_chain(state: &AppState, ms_access_token: &str) -> AppResult<AccountSession> {
    let xbl_response = state
        .http
        .post("https://user.auth.xboxlive.com/user/authenticate")
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .json(&serde_json::json!({
            "Properties": {
                "AuthMethod": "RPS",
                "SiteName": "user.auth.xboxlive.com",
                "RpsTicket": format!("d={ms_access_token}")
            },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT"
        }))
        .send()
        .await?;
    if !xbl_response.status().is_success() {
        return Err(AppError::Auth(
            "Xbox Live rechazó el token de Microsoft. Comprueba que la cuenta tenga Xbox Live."
                .into(),
        ));
    }
    let xbl: XblResponse = xbl_response.json().await?;
    let uhs = xbl
        .display_claims
        .xui
        .first()
        .map(|x| x.uhs.clone())
        .filter(|x| !x.is_empty())
        .ok_or_else(|| AppError::Auth("Xbox Live no devolvió el identificador de usuario.".into()))?;
    let xuid = xbl.display_claims.xui.first().and_then(|x| x.xid.clone());

    let xsts_response = state
        .http
        .post("https://xsts.auth.xboxlive.com/xsts/authorize")
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .json(&serde_json::json!({
            "Properties": {
                "SandboxId": "RETAIL",
                "UserTokens": [xbl.token]
            },
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT"
        }))
        .send()
        .await?;
    let xsts_status = xsts_response.status();
    if !xsts_status.is_success() {
        let body = xsts_response.text().await.unwrap_or_default();
        return Err(AppError::Auth(xsts_error_message(&body)));
    }
    let xsts: XblResponse = xsts_response.json().await?;

    let mc_response = state
        .http
        .post("https://api.minecraftservices.com/authentication/login_with_xbox")
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .json(&serde_json::json!({
            "identityToken": format!("XBL3.0 x={uhs};{}", xsts.token)
        }))
        .send()
        .await?;
    if !mc_response.status().is_success() {
        return Err(AppError::Auth(
            "Minecraft rechazó la sesión de Xbox. Verifica que la cuenta tenga una licencia de Minecraft: Java Edition."
                .into(),
        ));
    }
    let mc: MinecraftTokenResponse = mc_response.json().await?;

    let profile_response = state
        .http
        .get("https://api.minecraftservices.com/minecraft/profile")
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .bearer_auth(&mc.access_token)
        .send()
        .await?;
    if !profile_response.status().is_success() {
        return Err(AppError::Auth(
            "La cuenta de Microsoft no tiene un perfil de Minecraft: Java Edition."
                .into(),
        ));
    }
    let profile: MinecraftProfile = profile_response.json().await?;
    let skin_url = profile
        .skins
        .iter()
        .find(|s| s.state.eq_ignore_ascii_case("ACTIVE") && !s.url.is_empty())
        .map(|s| s.url.replacen("http://", "https://", 1));

    let expires_at = chrono::Utc::now()
        + chrono::Duration::seconds(mc.expires_in.max(60) as i64);
    Ok(AccountSession {
        account: Account {
            id: profile.id,
            name: profile.name,
            skin_url,
        },
        access_token: mc.access_token,
        xuid,
        expires_at,
    })
}

pub async fn restore_session(state: &AppState) -> AppResult<Option<Account>> {
    if let Some(session) = state.session().await {
        if session.expires_at > chrono::Utc::now() + chrono::Duration::seconds(120) {
            return Ok(Some(session.account));
        }
    }
    let Some(refresh_token) = secrets::get_refresh_token()? else {
        return Ok(None);
    };
    let config = state.config().await;
    let client_id = require_client_id(&config)?;
    let base = tenant_base(&config);
    let response = state
        .http
        .post(format!("{base}/token"))
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .form(&[
            ("client_id", client_id.as_str()),
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token.as_str()),
            ("scope", SCOPE),
        ])
        .send()
        .await?;
    let status = response.status();
    let token: TokenResponse = response.json().await.unwrap_or_default();
    if !status.is_success() || token.access_token.is_empty() {
        if matches!(
            token.error.as_deref(),
            Some("invalid_grant") | Some("interaction_required") | Some("consent_required")
        ) {
            let _ = secrets::delete_refresh_token();
            *state.auth.write().await = None;
            return Ok(None);
        }
        return Err(AppError::Auth(format!(
            "No se pudo renovar la sesión: {}",
            token.error.unwrap_or_else(|| "respuesta inválida".into())
        )));
    }
    if !token.refresh_token.is_empty() {
        secrets::set_refresh_token(&token.refresh_token)?;
    }
    let session = minecraft_chain(state, &token.access_token).await?;
    let account = session.account.clone();
    *state.auth.write().await = Some(session);
    Ok(Some(account))
}

pub async fn ensure_session(state: &AppState) -> AppResult<AccountSession> {
    if let Some(session) = state.session().await {
        if session.expires_at > chrono::Utc::now() + chrono::Duration::seconds(120) {
            return Ok(session);
        }
    }
    restore_session(state).await?;
    state.session().await.ok_or_else(|| {
        AppError::Auth(
            "Inicia sesión con tu cuenta de Microsoft para jugar. Ve a Perfil → Iniciar sesión."
                .into(),
        )
    })
}

pub async fn logout(state: &AppState) -> AppResult<()> {
    secrets::delete_refresh_token()?;
    *state.auth.write().await = None;
    *state.device_flow.lock() = None;
    Ok(())
}

fn xsts_error_message(body: &str) -> String {
    let value: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
    match value.get("XErr").and_then(|v| v.as_i64()) {
        Some(2148916233) => {
            "Esta cuenta de Microsoft no tiene Xbox Live. Crea una cuenta de Xbox y vuelve a intentarlo."
                .into()
        }
        Some(2148916235) => {
            "Xbox Live no está disponible en el país/región de esta cuenta.".into()
        }
        Some(2148916236) | Some(2148916237) => {
            "La cuenta requiere verificación de edad en Xbox Live.".into()
        }
        Some(2148916238) => {
            "La cuenta es de un menor y necesita formar parte de una familia de Xbox Live."
                .into()
        }
        Some(code) => format!("Xbox Live rechazó el inicio de sesión (XErr {code})."),
        None => "Xbox Live rechazó el inicio de sesión.".into(),
    }
}

fn safe_endpoint_error(body: &str) -> String {
    let value: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
    value
        .get("error_description")
        .or_else(|| value.get("error"))
        .and_then(|v| v.as_str())
        .map(|s| s.chars().take(300).collect())
        .unwrap_or_else(|| "error desconocido".into())
}
