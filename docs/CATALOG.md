# Catálogo de modpacks

El catálogo es un conjunto de archivos JSON publicados en un repositorio de GitHub. El launcher
los descarga en cada actualización, sin necesidad de publicar una nueva versión del ejecutable.

## Estructura del repositorio

```
catalog/
  index.json                 índice y noticias
  modpacks/
    mi-modpack.json          ficha completa de cada modpack
assets/
  modpacks/
    mi-modpack.png           icono subido desde Administración
```

Los archivos `.mrpack` o `.zip` de los modpacks **no** se publican con la API de contenidos:
deben estar alojados en una URL HTTPS estable (por ejemplo, un release asset de GitHub) y la ficha
debe incluir su SHA-256 y tamaño. El launcher solo sube metadatos e iconos; así los commits del
catálogo son pequeños y atómicos.

## `index.json`

```json
{
  "schemaVersion": 1,
  "generatedAt": "2026-12-12T00:00:00Z",
  "news": [
    {
      "id": "bienvenida",
      "title": "RustCraft Launcher ya está disponible",
      "body": "Texto de la noticia.",
      "date": "2026-12-12",
      "url": null,
      "pinned": true
    }
  ],
  "modpacks": [
    {
      "id": "mi-modpack",
      "name": "Mi Modpack",
      "summary": "Resumen corto para la tarjeta.",
      "author": "Tu nombre",
      "icon": "assets/modpacks/mi-modpack.png",
      "tags": ["fabric", "aventura"],
      "featured": true,
      "retired": false,
      "latest": {
        "version": "1.2.0",
        "minecraft": "1.21.1",
        "loader": "fabric",
        "loaderVersion": "0.20.1",
        "updatedAt": "2026-12-12T00:00:00Z",
        "size": 12345678,
        "javaMajor": 21
      },
      "detail": "modpacks/mi-modpack.json",
      "updatedAt": "2026-12-12T00:00:00Z"
    }
  ]
}
```

- `schemaVersion` debe ser `1`.
- `detail` es una ruta relativa al `index.json` y debe terminar en `.json`.
- `icon` puede ser una ruta relativa, una URL `https://` o un `data:image/...`.
- `latest` se sincroniza con la primera versión de la ficha al descargar el catálogo, pero es
  obligatorio mantenerlo coherente para clientes que solo lean el índice.
- Los modpacks con `retired: true` se ocultan de Explorar y no se descargan sus fichas.

## Ficha de modpack

```json
{
  "id": "mi-modpack",
  "name": "Mi Modpack",
  "description": "Descripción larga del modpack.",
  "author": "Tu nombre",
  "icon": "assets/modpacks/mi-modpack.png",
  "tags": ["fabric", "aventura"],
  "featured": true,
  "retired": false,
  "links": [
    { "label": "Modrinth", "url": "https://modrinth.com/modpack/mi-modpack" }
  ],
  "versions": [
    {
      "version": "1.2.0",
      "minecraft": "1.21.1",
      "loader": "fabric",
      "loaderVersion": "0.20.1",
      "format": "mrpack",
      "downloadUrl": "https://github.com/usuario/repo/releases/download/v1.2.0/mi-modpack.mrpack",
      "fileName": "mi-modpack.mrpack",
      "sha256": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
      "size": 12345678,
      "changelog": "Cambios de esta versión.",
      "releasedAt": "2026-12-12T00:00:00Z",
      "javaMajor": 21
    }
  ]
}
```

**La primera versión de la lista es la última publicada.** El editor de Administración permite
reordenarlas.

### Campos de versión

| Campo | Obligatorio | Notas |
| --- | --- | --- |
| `version` | Sí | Máx. 64 caracteres, único dentro del modpack. |
| `minecraft` | Sí | Versión de Minecraft, por ejemplo `1.21.1`. |
| `loader` | Sí | `vanilla`, `fabric`, `forge`, `neoforge` o `quilt`. |
| `loaderVersion` | Sí salvo vanilla | Debe existir para ese Minecraft. |
| `format` | Sí | `none`, `mrpack` o `zip`. |
| `downloadUrl` | Sí si `format != none` | Solo HTTPS. |
| `sha256` | Sí si `format != none` | 64 caracteres hexadecimales. |
| `size` | Sí si `format != none` | Debe ser mayor que 0. |
| `fileName` | No | Se sanea antes de usarlo en disco. |
| `changelog` | No | Máx. 50 000 caracteres. |
| `releasedAt` | Recomendado | RFC 3339. |
| `javaMajor` | No | Se detecta por la versión si falta. |

`format: "none"` crea un perfil base (Minecraft + loader) sin archivo descargable. Es el modo de
los perfiles iniciales del catálogo.

### Formatos de archivo

- **`.mrpack`**: se lee `modrinth.index.json`, se descargan los archivos declarados y se aplican
  los `overrides`. Los hashes SHA-1/SHA-512 del manifiesto se verifican.
- **`.zip`**: se extrae como carpeta de juego (`mods/`, `config/`, etc.) con protección contra
  path traversal. No requiere un manifiesto de Modrinth.

## Publicación desde el launcher

**Administración → Repositorio y token**:

1. Indica propietario, repositorio, rama y carpeta (`catalog` por defecto).
2. Pega un token de GitHub con permiso de escritura de contenidos sobre ese repositorio.
   - Fine-grained: `Contents: Read and write` en el repositorio.
   - Classic: scope `repo`.
3. Conecta. El token se valida contra la API y se guarda en el Administrador de credenciales de
   Windows.

**Ficha del modpack**:

1. Rellena ID, nombre, autor, descripción, etiquetas, enlaces y destacado.
2. Sube el icono (PNG/JPEG/WebP/SVG, máx. 3 MB).
3. Define las versiones, con URL, SHA-256 y tamaño. El botón **Elegir y calcular SHA-256** calcula
   el hash y el tamaño desde el archivo local y rellena el formato.
4. Pulsa **Validar ficha** y después **Publicar en GitHub**.

La publicación crea un **commit atómico** con:

- el icono en `assets/modpacks/<id>.<ext>`,
- la ficha en `catalog/modpacks/<id>.json`,
- el `index.json` actualizado.

Si el `index.json` remoto no es válido, la publicación se cancela para no sobrescribirlo.

### Retirar un modpack

**Gestionar publicados → Retirar** pone `retired: true` en el índice y en la ficha. El modpack
desaparece de Explorar, pero sus archivos y perfiles instalados no se tocan. **Reactivar** lo
vuelve a publicar. Los perfiles ya instalados conservan su versión y pueden actualizarse cuando
se reactive.

## Resolución en el cliente

- Si `catalogUrl` está vacío, se deriva:
  `https://raw.githubusercontent.com/{owner}/{repo}/{branch}/{catalogPath}/index.json`.
- Si la descarga remota falla, se usa la caché validada; si tampoco existe, el catálogo seed
  incluido en el binario.
- El resultado indica `source: remote | cache | seed` y una advertencia cuando corresponde.
- Solo se escribe en caché un catálogo que haya pasado **toda** la validación.
- Antes de instalar un modpack se verifica su SHA-256. Un archivo corrupto o manipulado se rechaza.

## Límites y validaciones

- Máximo 500 modpacks por índice y 200 versiones por modpack.
- IDs: minúsculas, números y guiones (slug).
- Etiquetas: máximo 20, 40 caracteres cada una.
- Descripción: máximo 20 000 caracteres.
- Enlaces: solo HTTPS y etiqueta obligatoria.
- Iconos: PNG/JPEG/WebP/SVG, máximo 3 MB.
- Descargas: solo HTTPS y hash obligatorio en formatos con archivo.
