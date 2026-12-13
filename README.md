# RustCraft Launcher

Launcher de Minecraft moderno para Windows, escrito en **Rust + Tauri 2** con interfaz
**React + TypeScript**. Instala Minecraft y modpacks de forma real, mantiene el catálogo en GitHub
y admite dos tipos de cuenta: **Premium** (inicio de sesión oficial de Microsoft con verificación de licencia de Minecraft: Java Edition) y **No Premium** (cuenta local, solo nombre de usuario, sin licencia oficial).

![RustCraft](assets/icon.svg)

## Qué hace

- **Motor propio de instalación**: Vanilla, Fabric, NeoForge, Forge y Quilt, con librerías,
  assets, natives, logging y verificación de integridad.
- **Perfiles aislados**: cada modpack tiene sus propios mods, configuraciones, mundos y recursos.
- **Catálogo remoto en GitHub**: noticias, fichas, versiones, iconos y actualizaciones sin
  recompilar el launcher.
- **Administración integrada**: crea y edita fichas, calcula SHA-256, sube iconos y publica con
  commits atómicos mediante la API de GitHub.
- **Importación y exportación**: `.mrpack` de Modrinth, ZIP de carpeta de juego, duplicado y
  exportación portable.
- **Cuentas Premium y No Premium**: las Premium usan device code OAuth y la cadena Xbox Live → Minecraft con verificación de licencia, y guardan su refresh token en el Administrador de credenciales de Windows. Las No Premium son locales (nombre + UUID offline), no tienen licencia oficial y no usan servicios de Microsoft ni de Mojang. Puedes guardar varias de cada tipo y cambiar entre ellas.
- **Descargas reales**: streaming, reanudación por HTTP Range, límite de velocidad, concurrencia,
  cancelación y progreso en vivo.
- **Interfaz oscura con acentos naranja**, tarjetas de modpacks, barra lateral, modales y diseño
  adaptable.

## Requisitos

- Windows 10/11 x64
- WebView2 Runtime
- Para compilar: Rust stable con MSVC, Visual Studio Build Tools (C++), Node.js 20+ y npm

## Inicio rápido

```powershell
npm install
npm run tauri dev
```

Compilar el instalador:

```powershell
npm run tauri build
```

El instalador NSIS queda en
`src-tauri/target/release/bundle/nsis/RustCraft Launcher_0.1.0_x64-setup.exe`.

## Configuración externa

### Microsoft

RustCraft no incluye credenciales. Crea una aplicación pública en Microsoft Entra y pega su
**Application (client) ID** en **Configuración → Cuenta Microsoft**. Instrucciones completas en
[`docs/AUTH.md`](docs/AUTH.md).

### Catálogo y GitHub

En **Administración** indica `propietario/repositorio`, rama y carpeta del catálogo, y conecta un
token de GitHub con permiso de escritura de contenidos. El token se guarda en el Administrador de
credenciales de Windows.

El catálogo se resuelve como:

```
https://raw.githubusercontent.com/{owner}/{repo}/{branch}/{catalogPath}/index.json
```

También puedes fijar una URL propia en **Configuración → Catálogo**.

Formato y publicación: [`docs/CATALOG.md`](docs/CATALOG.md).

## Documentación

- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — capas, módulos, eventos, instalación y seguridad.
- [`docs/AUTH.md`](docs/AUTH.md) — Microsoft Entra, device code y almacenamiento de tokens.
- [`docs/CATALOG.md`](docs/CATALOG.md) — esquema JSON, publicación, retiro y verificación.
- [`docs/BUILD.md`](docs/BUILD.md) — compilación, instalador, portable, CI y problemas comunes.

## Estructura

```
assets/          icono fuente
catalog/         catálogo seed incluido en el binario
docs/            documentación
src/             React + TypeScript (páginas, componentes, estado, API)
src-tauri/       backend Rust, motor Minecraft, configuración Tauri
  src/minecraft/ instalación, loaders, lanzamiento
```

## Seguridad

- Dos tipos de cuenta: **Premium** (Microsoft, licencia verificada) y **No Premium** (local, nombre + UUID offline). Ver `docs/ACCOUNTS.md`.
- Los permisos y la identidad de lanzamiento se deciden en Rust, no en la interfaz.
- Tokens de Microsoft solo en el Administrador de credenciales de Windows (uno por cuenta); las cuentas No Premium no guardan secretos.
- HTTPS obligatorio y verificación SHA-1/SHA-256.
- Protección contra path traversal en ZIP y `.mrpack`.
- CSP restrictiva y escritura atómica de configuración y perfiles.

## Estado y límites conocidos

- El launcher comprueba releases de GitHub y ofrece el enlace oficial de descarga. La
  autoinstalación silenciosa del launcher aún no está conectada.
- La instalación de Forge/NeoForge ejecuta el instalador oficial, por lo que requiere conexión y
  Java compatible.
- Los archivos `.mrpack`/`.zip` de los modpacks se alojan externamente (por ejemplo, en releases de
  GitHub); el launcher publica metadatos e iconos, no archivos grandes.
- Sin firma de código, Windows SmartScreen puede advertir en la primera ejecución.

## Licencia

MIT. Consulta [`LICENSE`](LICENSE).

RustCraft no está afiliado a Mojang Studios ni a Microsoft.
