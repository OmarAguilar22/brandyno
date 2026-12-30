<p align="center"><img src="brandino.svg" alt="Logo de Brandino" width="120"></p>

# Brandino

Navegador web de escritorio, ligero y centrado en la privacidad, escrito en Rust para Windows, macOS y Linux.

Brandino no incluye su propio motor: usa el WebView que ya trae el sistema. Así el programa pesa poco y el motor se actualiza junto con el sistema operativo.

| Sistema | Motor |
|---|---|
| Windows | WebView2 (Chromium) |
| macOS | WKWebView (WebKit) |
| Linux | WebKitGTK |

> Versión 0.1.0, en desarrollo.

## Qué hace

**Navegación**
- Pestañas que hibernan para liberar memoria: a los 10 minutos sin uso, o cuando hay más de 5 despiertas.
- Barra única para buscar o escribir una dirección, con autocompletado desde el historial.
- Página de inicio con favoritos, los sitios más visitados y fondo personalizable (foto propia o galería en línea).
- Descargas, y apertura de archivos PDF en una pestaña.
- Aviso cuando la conexión con un sitio no está cifrada.

**Personalización**
- Buscadores: DuckDuckGo (predeterminado), Google, Bing y Brave Search. Se pueden añadir otros.
- Tema oscuro para la interfaz y, por separado, un modo dark que oscurece las páginas web.
- Español e inglés. Se añaden más idiomas copiando un archivo `.json`; Ajustes muestra la carpeta.
- Perfiles independientes, cada uno con su historial, favoritos, ajustes, cookies y sesiones.
- Importación de favoritos desde Chrome, Edge, Brave y Firefox.

**Privacidad y seguridad**
- Ventana de incógnito: no guarda historial, cookies ni datos de sitios.
- Las contraseñas se guardan en el almacén del sistema (Administrador de credenciales, Llavero o Secret Service), nunca en archivos de Brandino. Para verlas hay que verificarse en el equipo.
- Las contraseñas solo se manejan en sitios HTTPS o en `localhost`.
- Las sugerencias de búsqueda vienen desactivadas, porque envían al buscador lo que se escribe.
- Las herramientas de desarrollo no se incluyen en la compilación normal.

## Atajos de teclado

En macOS se usa `Cmd` en lugar de `Ctrl`.

| Atajo | Acción |
|---|---|
| `Ctrl+T` | Nueva pestaña |
| `Ctrl+W` | Cerrar pestaña |
| `Ctrl+L` | Ir a la barra de direcciones |
| `Ctrl+O` | Abrir un archivo |
| `Ctrl+H` (`Cmd+Y` en macOS) | Historial |
| `Ctrl+Mayús+N` | Nueva ventana de incógnito |

## Compilar y ejecutar

Hace falta [Rust](https://rustup.rs) reciente (edición 2024) y, según el sistema:

- **Windows:** WebView2 Runtime, ya incluido en Windows 11.
- **macOS:** las herramientas de línea de comandos de Xcode.
- **Linux (Debian/Ubuntu):**
  ```sh
  sudo apt install build-essential pkg-config libgtk-3-dev libwebkit2gtk-4.1-dev
  ```

```sh
cargo run                                  # desarrollo
cargo build --release                      # ejecutable en target/release/
cargo run --release --features devtools    # con herramientas de desarrollo (F12)
cargo test                                 # pruebas
```

Para abrir directamente en incógnito, ejecuta `brandino --incognito`.

## Extensiones y bloqueo de anuncios

Las extensiones no vienen incluidas en el repositorio.

- **Windows:** copia la carpeta descomprimida de una extensión de Chrome dentro de `extensiones`, junto al ejecutable. Instala solo extensiones de confianza: Brandino no verifica su firma.
  Para instalar o actualizar uBlock Origin Lite, cierra Brandino y ejecuta `powershell -ExecutionPolicy Bypass -File scripts\actualizar-ubol.ps1`. Repítelo de vez en cuando: sus filtros solo se actualizan con la extensión.
- **macOS y Linux:** el motor no admite extensiones de Chrome. Para bloquear anuncios, copia uBlock Origin Lite descomprimido en `extensiones/ubol`, dentro de la carpeta de datos. Brandino convierte sus reglas al formato de WebKit; las que WebKit no puede expresar se omiten.

## Dónde se guardan los datos

| Sistema | Carpeta |
|---|---|
| Windows | `%APPDATA%\brandino` |
| macOS | `~/Library/Application Support/brandino` |
| Linux | `$XDG_DATA_HOME/brandino` o `~/.local/share/brandino` |

## Estructura del código

La ventana usa [`tao`](https://github.com/tauri-apps/tao) y el WebView, [`wry`](https://github.com/tauri-apps/wry).

| Ruta | Contenido |
|---|---|
| `src/main.rs` | Arranque y bucle de eventos |
| `src/app/` | Estado de la ventana: pestañas, comandos, eventos, hibernación |
| `src/*.html`, `src/i18n.js` | Interfaz: barra, página de inicio y ajustes |
| `src/idiomas/` | Textos en español e inglés |
| `src/plataforma.rs` | Diferencias entre Windows, macOS y Linux |
| `src/filtros.rs`, `src/extensiones.rs` | Bloqueo de anuncios y extensiones |
| `src/claves.rs` | Contraseñas en el almacén del sistema |
| `src/perfil.rs`, `src/ajustes.rs` | Perfiles, rutas de datos y ajustes |
| `src/historial.rs`, `src/favoritos.rs`, `src/importar.rs` | Historial, favoritos e importación |

La lógica pura vive en su módulo junto a sus pruebas; `App` solo coordina.

## Ramas

`feature/...` → `develop` → `releaseQA` → `master`

| Rama | Uso |
|---|---|
| `feature/...` | Un cambio concreto; sale de `develop` |
| `develop` | Integración |
| `releaseQA` | Pruebas antes de publicar |
| `master` | Versión estable |
