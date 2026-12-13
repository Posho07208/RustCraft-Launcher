# Cuentas: Premium y No Premium

RustCraft permite guardar varias cuentas de dos tipos y cambiar entre ellas sin perder perfiles,
configuración ni mundos (las instancias no dependen de la cuenta).

| | Premium (`microsoft`) | No Premium (`offline`) |
| --- | --- | --- |
| Alta | Inicio de sesión oficial de Microsoft (device code) | Solo un nombre de usuario |
| Licencia | Se comprueba que la cuenta tiene perfil de Minecraft: Java Edition | **No tiene licencia**; la interfaz nunca la presenta como oficial |
| Secretos | Refresh token por cuenta en el almacén seguro del sistema | Ninguno |
| Identidad | Nombre, UUID y token oficiales | Nombre + UUID offline determinista |
| Dónde se puede jugar | Un jugador y servidores con autenticación | Un jugador y servidores con `online-mode=false` |

## Qué se guarda y dónde

* `config.json` → `accounts[]` (`id`, `name`, `kind`, `skinUrl`, `addedAt`) y `activeAccount`. **Sin tokens.**
* Almacén seguro del sistema → `microsoft-refresh-token:<uuid>` por cada cuenta Microsoft.
* `save_config` ignora cualquier `accounts` / `activeAccount` que llegue de la interfaz: solo se
  modifican con los comandos `accounts_*`, así una copia desactualizada del frontend no puede borrarlas.

## UUID offline

Se calcula en Rust (`accounts::offline_uuid`) igual que `UUID.nameUUIDFromBytes("OfflinePlayer:<nombre>")`
de Java: MD5 de la cadena con los bits de versión 3 y variante RFC 4122. Es el mismo UUID que usa un
servidor con `online-mode=false`, por lo que el inventario y los datos del jugador son coherentes.
Ejemplo: `Notch` → `b50ad385-829d-3141-a216-7e7d7539ba7f`.

> Al renombrar una cuenta No Premium cambia su UUID. Los datos de jugador de mundos anteriores quedan
> asociados al nombre viejo (la interfaz lo advierte).

Validación del nombre (en Rust, la interfaz solo la replica para dar respuesta inmediata):
3-16 caracteres ASCII: letras, números y `_`. No se permiten dos cuentas No Premium con el mismo nombre
(sin distinguir mayúsculas).

## Permisos (`permissions.rs`)

| Capacidad | Sin cuenta | Premium | No Premium |
| --- | :-: | :-: | :-: |
| Explorar / Descargar / Instalar / Administrar | ✔ | ✔ | ✔ |
| Jugar | ✘ (hay que crear o elegir una cuenta) | ✔ si la licencia se verifica | ✔ |

La interfaz recibe un `Capabilities` calculado en Rust solo para representarlo. `instance_launch`
vuelve a comprobarlo en el backend (`accounts::launch_identity`), de modo que ocultar o mostrar
botones nunca es la protección real.

## Lanzamiento

`minecraft::launch::launch_instance` es el **mismo código** para todas las cuentas. Solo cambia la
`LaunchIdentity` que recibe:

| Argumento | Premium | No Premium |
| --- | --- | --- |
| `--username` | nombre oficial | nombre de la cuenta local |
| `--uuid` | UUID oficial | UUID offline |
| `--accessToken` | token de Minecraft (en memoria) | `0` |
| `--userType` | `msa` | `legacy` |
| `--clientId`, `--xuid` | los de la sesión | se omiten (valor vacío) |

No se modifican `.jar` ni se aplican parches: solo se usan los argumentos de línea de comandos del cliente.

## Comandos Tauri

`accounts_list`, `accounts_add_offline`, `accounts_rename_offline`, `accounts_set_active`,
`accounts_remove`, `auth_start`, `auth_complete` (los dos últimos, flujo Microsoft; ahora devuelven
`AccountsState`). Sustituyen a `auth_status`, `auth_restore` y `auth_logout`.

## Limitaciones conocidas

* El token de Minecraft no incluye el correo de la cuenta Microsoft; se muestra el nombre de jugador de
  Minecraft (no el gamertag de Xbox, que requeriría otro permiso).
* La comprobación de licencia usa la existencia del perfil de Minecraft: Java (`/minecraft/profile`).
* Cerrar el diálogo de inicio de sesión de Microsoft no cancela la espera en segundo plano (hasta 20 min);
  si el usuario completa el código después, la cuenta se guarda igualmente.
