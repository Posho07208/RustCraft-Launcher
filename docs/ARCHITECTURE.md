# Arquitectura de RustCraft Launcher

RustCraft es un launcher de Minecraft construido con **Tauri 2**. Todo lo que toca red, disco,
archivos, procesos o credenciales vive en Rust. React se limita a presentar estado y enviar
comandos: no hay descargas, instalaciones ni autenticación simuladas en el frontend.

```
┌──────────────────────────────────────────────────────────────┐
│  UI React + TypeScript (src/)                                │
│  páginas, modales, estado global, toasts, eventos en vivo     │
└───────────────▲──────────────────────────┬───────────────────┘
                │ eventos Tauri            │ invoke(command)
┌───────────────┴──────────────────────────▼───────────────────┐
│  Puente Tauri (src-tauri/src/commands.rs, lib.rs)            │
│  validación de argumentos, serialización de DTO camelCase    │
└───────────────▲──────────────────────────┬───────────────────┘
                │                          │
┌───────────────┴──────────────────────────▼───────────────────┐
│  Núcleo Rust (src-tauri/src/)                                │
│  catálogo · instancias · motor Minecraft · auth · GitHub     │
│  descargas reanudables · Java · ZIP seguro · credenciales    │
└──────────────────────────────────────────────────────────────┘
```

## Capas y módulos

| Módulo | Responsabilidad |
| --- | --- |
| `error.rs` | `AppError` + `AppResult`, mensajes en español para la UI. |
| `models.rs` | DTO canónicos (`camelCase`). Fuente de verdad de `src/lib/types.ts`. |
| `config.rs` | Carga/guardado de `config.json` con respaldo si está corrupto. |
| `paths.rs` | Layout de datos: `shared/`, `instances/<id>/game`, caché, Java. |
| `state.rs` | `AppState`: config, cliente HTTP, descargador, procesos, sesión. |
| `download.rs` | Descargas en streaming con `.part`, `Range`, SHA-1/SHA-256, límite global, cancelación y eventos. |
| `catalog.rs` | Descarga y validación del catálogo remoto; fallback a caché y seed. |
| `archive.rs` | Extracción ZIP con protección contra path traversal y bombas de tamaño. |
| `mrpack.rs` | Lectura de `.mrpack` (Modrinth): `modrinth.index.json`, overrides, hashes. |
| `instances.rs` | CRUD de perfiles, metadatos, mods, duplicado, exportación, mundos. |
| `java.rs` | Detección/probe de Java, descarga de Temurin y elección por versión de MC. |
| `minecraft/mod.rs` | Manifest de Mojang y resolución de versiones vanilla. |
| `minecraft/version.rs` | Herencia de versiones, reglas, argumentos, natives, classpath. |
| `minecraft/loader.rs` | Fabric, Quilt, Forge y NeoForge: metadatos, instaladores y perfiles. |
| `minecraft/install.rs` | Orquestación: librerías, assets, natives, logging, archivos de modpack, estado final. |
| `minecraft/launch.rs` | Línea de comandos JVM/game, variables, logging, proceso y parada. |
| `auth.rs` | Flujo device code de Microsoft, cadena XBL → XSTS → Minecraft, refresh token **por cuenta**. |
| `accounts.rs` | Administrador unificado de cuentas (Microsoft y No Premium), UUID offline, `LaunchIdentity`. |
| `permissions.rs` | Permisos centralizados (`Capabilities`): explorar/instalar/descargar/administrar/jugar. |
| `secrets.rs` | Tokens en el Administrador de credenciales de Windows vía `keyring`. |
| `github.rs` | API de GitHub: estado, token, publicación atómica del catálogo, retiro, hash. |
| `commands.rs` | Superficie pública invocable desde React. |
| `lib.rs` | Arranque, estado compartido, registro de plugins y comandos. |

## Contrato frontend ↔ Rust

- Los comandos usan `snake_case` (`instance_create`, `catalog_publish`).
- Los argumentos JS se envían en `camelCase` y Tauri los mapea a los parámetros Rust.
- Los DTO se serializan en `camelCase` (`mcVersion`, `loaderVersion`, `sha256`).
- Eventos emitidos por el backend:

| Evento | Payload | Uso |
| --- | --- | --- |
| `download-progress` | `DownloadProgress` | Barras por archivo, velocidad, cancelación. |
| `install-progress` | `InstallProgress` | Etapa y porcentaje de la instalación. |
| `install-log` | `{ instanceId, line }` | Consola de instalación. |
| `instance-event` | `InstanceEvent` | Inicio/parada/error de Minecraft. |

`instance_install`, `instance_update` e `instance_launch` son operaciones largas: la UI escucha
eventos y no bloquea la ventana esperando la promesa.

## Flujo de instalación

1. **Resolver** la versión de Minecraft y el loader (Fabric/Quilt meta, Forge/NeoForge installer).
2. **Versión**: descargar el JSON de Mojang y aplicar herencia de `inheritsFrom`.
3. **Loader**: ejecutar el instalador oficial cuando corresponde y leer el perfil resultante.
4. **Librerías** compartidas en `shared/libraries`, verificando SHA-1.
5. **Assets** en `shared/assets` con índice y objetos por hash.
6. **Natives** extraídos a la carpeta de la instancia.
7. **Logging** y configuración del cliente.
8. **Modpack** (si aplica): descargar el archivo, verificar SHA-256, extraer `overrides` y archivos.
9. **Estado**: `ready` o `error` con mensaje persistido en `instance.json`.

Las librerías y assets se comparten entre perfiles; los mods, configs, mundos y recursos viven
aislados en `instances/<id>/game`.

## Persistencia en disco

En Windows los datos de la aplicación viven en `%APPDATA%\com.rustcraft.launcher`:

```
config.json                     configuración global
cache/                          catálogo, manifest de Mojang, metadatos
java/                           runtimes Temurin gestionados
logs/                           logs del launcher
game/
  shared/
    libraries/                  librerías comunes
    assets/                     assets de Minecraft
    versions/                   JSON y jars de versiones
  instances/<id>/
    instance.json               metadatos del perfil
    game/
      mods/  config/  saves/  resourcepacks/  screenshots/  logs/
```

`game_dir` puede cambiarse en Configuración. El launcher nunca confía en rutas guardadas sin
validarlas: al cargar un perfil se recalcula su carpeta a partir del ID.

## Seguridad

- **HTTPS obligatorio** para catálogo, descargas e iconos remotos.
- **Path traversal**: ZIP y `.mrpack` se validan entrada por entrada; nunca se escribe fuera del destino.
- **Integridad**: SHA-1 para artefactos de Mojang, SHA-256 para modpacks y archivos publicados.
- **Escritura atómica** de JSON (temporal + rename) para no corromper configuración o perfiles.
- **Credenciales**: refresh token de Microsoft y token de GitHub en el Administrador de credenciales
  de Windows. Nunca en el ejecutable, el catálogo ni los logs.
- **CSP** restrictiva y sin `shell`/ejecución arbitraria desde la UI.
- **Validación del catálogo**: esquema, IDs, URLs, tamaños y límites antes de aceptar datos remotos.

## Añadir funcionalidad

1. Añade el DTO en `models.rs` y su espejo en `src/lib/types.ts`.
2. Implementa la lógica en el módulo Rust correspondiente (nunca en React).
3. Expón un comando en `commands.rs` y regístralo en `lib.rs`.
4. Añade el método en `src/lib/api.ts`.
5. Si es una operación larga, emite eventos y actualiza el estado en `LauncherContext`.

Consulta también:

- [`docs/AUTH.md`](AUTH.md) — autenticación de Microsoft.
- [`docs/CATALOG.md`](CATALOG.md) — formato del catálogo y publicación.
- [`docs/BUILD.md`](BUILD.md) — compilación, instalador y CI.
