# Autenticación de Microsoft

RustCraft usa **solo el flujo oficial de Microsoft** (OAuth 2.0 device code) y la cadena de
autenticación de Minecraft para las cuentas **Premium**. Las cuentas **No Premium** (locales) son
independientes de este flujo y se describen en [ACCOUNTS.md](ACCOUNTS.md).

## 1. Crear la aplicación en Microsoft Entra

1. Entra en <https://entra.microsoft.com> o en el portal de Azure.
2. **Aplicaciones** → **Registros de aplicaciones** → **Nuevo registro**.
3. Nombre: `RustCraft Launcher` (o el tuyo).
4. Tipos de cuenta compatibles:
   - `consumers` si solo usarás cuentas personales de Microsoft.
   - `organizations` si es para una organización.
   - `common` si quieres permitir ambas (recomendado para un launcher público).
5. **No** hace falta configurar URI de redirección para device code.
6. En **Autenticación** → **Configuración avanzada** → **Permitir flujos de cliente público**:
   selecciona **Sí** y guarda. Sin esto Microsoft devuelve `AADSTS7000218`.
7. Copia el **Application (client) ID**.

El client ID de una aplicación pública **no es un secreto**, pero RustCraft no lo incrusta en el
ejecutable: se configura en el launcher y se guarda en `config.json`. Así cada distribuidor puede
usar su propia app de Entra.

## 2. Configurarlo en RustCraft

En **Configuración → Cuenta Microsoft**:

- **Application (client) ID**: el GUID copiado.
- **Tenant**: `consumers`, `organizations`, `common` o el ID de un tenant concreto.
  Debe ser compatible con el tipo de cuenta elegido al registrar la app.

También puedes editarlo directamente en `%APPDATA%\com.rustcraft.launcher\config.json`:

```json
{
  "auth": {
    "clientId": "00000000-0000-0000-0000-000000000000",
    "tenant": "consumers"
  }
}
```

Sin client ID, el botón **Iniciar sesión** permanece deshabilitado y el perfil explica qué falta.

## 3. Flujo

1. `auth_start` solicita un código a `https://login.microsoftonline.com/{tenant}/oauth2/v2.0/devicecode`
   con el scope `XboxLive.signin offline_access`.
2. La UI muestra `userCode` y abre la página de verificación de Microsoft.
3. `auth_complete` hace polling al endpoint de token respetando `interval` y `expires_in`.
4. Con el token de Microsoft se obtiene:
   - Xbox Live: `user.auth.xboxlive.com/user/authenticate`
   - XSTS: `xsts.auth.xboxlive.com/xsts/authorize`
   - Minecraft: `api.minecraftservices.com/authentication/login_with_xbox`
   - Perfil: `api.minecraftservices.com/minecraft/profile`
5. Se devuelve `Account { id, name, skinUrl }` y se guarda el **refresh token**.

Los tokens de acceso viven solo en memoria. El refresh token se guarda en el Administrador de
credenciales de Windows mediante `keyring`; nunca se escribe en JSON, logs ni catálogo.

## 4. Sesión y cierre

- Cada cuenta Microsoft guarda su propio refresh token (`microsoft-refresh-token:<uuid>`) en el almacén seguro.
- Al cambiar de cuenta activa (`accounts_set_active`) y al lanzar el juego se renueva la sesión de esa cuenta
  y se vuelve a comprobar que tiene perfil de Minecraft: Java Edition.
- `accounts_remove` (Cerrar sesión) elimina el refresh token de esa cuenta y su sesión en memoria.
- Si Microsoft invalida la sesión, se avisa y hay que volver a iniciar sesión con esa cuenta.
- Migración: el token único de versiones anteriores (`microsoft-refresh-token`) se convierte en una cuenta
  guardada la primera vez que se abre el launcher con el Client ID configurado.

## 5. Problemas frecuentes

| Código / síntoma | Causa | Solución |
| --- | --- | --- |
| `AADSTS700016` | Client ID o tenant incorrecto. | Revisa el GUID y el tenant. |
| `AADSTS7000218` | Flujo de cliente público desactivado. | Actívalo en Autenticación. |
| `AADSTS50020` | Cuenta no admitida por el tenant. | Usa `consumers`, `common` o el tenant correcto. |
| La cuenta no tiene Minecraft | No posee Java Edition. | El launcher no puede evitar esta restricción de Mojang. |
| Cuenta infantil | El titular debe aprobar el acceso. | Revisa el control parental de Microsoft. |

## Requisitos de seguridad

- No publiques tokens, refresh tokens ni capturas con ellos.
- Las cuentas No Premium no usan tokens ni contraseñas; no mezcles su lógica con la de Microsoft.
- Si distribuyes el launcher, documenta tu propio client ID y su política de privacidad.
