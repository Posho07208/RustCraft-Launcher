# Compilación y distribución

## Requisitos

- **Windows 10/11 x64**.
- **Rust stable** con el target `x86_64-pc-windows-msvc`.
- **Visual Studio Build Tools** con “Desktop development with C++” (MSVC + Windows SDK).
- **Node.js 20 o superior** y npm.
- **WebView2 Runtime** (incluido en Windows 10/11 actualizados; el instalador NSIS puede
  descargarlo si falta).
- **NSIS** no hace falta instalarlo: Tauri descarga su copia al empaquetar.

Verificación rápida:

```powershell
rustc --version
cargo --version
node --version
npm --version
```

Si `cargo` no encuentra `link.exe`, instala Build Tools o ejecuta desde una consola con el entorno
de Visual Studio cargado.

## Desarrollo

```powershell
npm install
npm run tauri dev
```

Tauri arranca Vite en `http://localhost:1420` y abre la ventana. Los cambios de React se recargan
en caliente; los de Rust requieren reiniciar el proceso.

Comprobaciones:

```powershell
npm run check          # TypeScript estricto
npm run build          # tsc + Vite de producción
cd src-tauri
cargo check            # backend
```

## Compilar el instalador

```powershell
npm run tauri build
```

Salidas habituales:

```
src-tauri/target/release/rustcraft-launcher.exe
src-tauri/target/release/bundle/nsis/RustCraft Launcher_0.1.0_x64-setup.exe
```

El bundle configurado es **NSIS por usuario** (`installMode: currentUser`), sin permisos de
administrador y con selector de idioma español/inglés.

### Versión portable

El ejecutable de `target/release` es autónomo respecto a los assets del frontend (se incrustan en
el binario), pero **requiere WebView2**, que ya está presente en Windows 10/11 actualizados. El
workflow de release genera además un ZIP portable:

```
RustCraft-Launcher-<version>-portable.zip
  rustcraft-launcher.exe
  LEEME.txt
```

Un ZIP portable no instala accesos directos ni actualiza automáticamente. Para distribución
general se recomienda el instalador NSIS.

## Iconos

Los iconos de `src-tauri/icons` se generan desde `assets/icon.svg`:

```powershell
npm run tauri icon assets/icon.svg
```

## Variables y secretos

No hay secretos compilados en el ejecutable.

- **Client ID de Microsoft**: se configura en la app (`config.json`). Ver [`AUTH.md`](AUTH.md).
- **Token de GitHub**: se introduce en Administración y se guarda en el Administrador de
  credenciales de Windows.
- **Firma de código** (opcional): se puede configurar en el CI con un certificado y su contraseña.
  Sin firma, Windows SmartScreen mostrará una advertencia en la primera ejecución.

## GitHub Actions

### CI (`.github/workflows/ci.yml`)

En cada push o pull request:

- `npm ci`, `npm run check` y `npm run build`.
- `cargo check` en Windows.

### Release (`.github/workflows/release.yml`)

Se dispara con un tag `v*` o manualmente. Compila en Windows, genera el instalador NSIS, crea un
ZIP portable y publica los artefactos en la release de GitHub.

Pasos para publicar una versión:

1. Actualiza la versión en:
   - `package.json`
   - `src-tauri/tauri.conf.json`
   - `src-tauri/Cargo.toml`
2. Haz commit y crea el tag:

   ```powershell
   git tag v0.1.0
   git push origin v0.1.0
   ```

3. El workflow construye y adjunta:
   - `RustCraft Launcher_0.1.0_x64-setup.exe`
   - `RustCraft-Launcher-0.1.0-portable.zip`

El repositorio de releases que consulta **Configuración → Actualizaciones** se configura en
`updatesRepo` (`propietario/repositorio`).

## Actualizaciones

- **Catálogo**: se descarga de GitHub al iniciar o al pulsar “Actualizar catálogo”.
- **Modpacks**: cada perfil compara su versión con el catálogo y muestra “Actualizar”.
- **Launcher**: `launcher_update_check` consulta la última release de GitHub y ofrece el enlace de
  descarga oficial. La instalación silenciosa dentro de la app aún no está conectada
  (`tauri-plugin-updater` no está integrado); por eso no se promete una actualización automática
  que no existe.

## Problemas comunes

| Síntoma | Causa / solución |
| --- | --- |
| `link.exe not found` | Falta MSVC Build Tools o el entorno de VS. |
| La ventana queda en blanco en dev | Vite no está en el puerto 1420 o el CSP de desarrollo bloquea el HMR. |
| Error al empaquetar NSIS | Sin conexión para descargar NSIS; revisa el proxy o la caché de Tauri. |
| `Failed to load transformWithEsbuild` | Vite 8 usa Oxc; el proyecto ya configura `minify: "oxc"`. |
| WebView2 no encontrado | Instala el Evergreen WebView2 Runtime. |
| SmartScreen advierte | Ejecutable sin firma; firma el instalador o usa “Más información”. |
| `cargo check` tarda mucho la primera vez | Compilación de dependencias; las siguientes son incrementales. |

## Estructura del proyecto

```
assets/                 icono fuente
catalog/                catálogo seed incluido en el binario
docs/                   arquitectura, auth, catálogo y compilación
src/                    React + TypeScript
src-tauri/              backend Rust y configuración Tauri
  src/minecraft/        motor de instalación y lanzamiento
  capabilities/         permisos de ventana
  icons/                iconos generados
```
