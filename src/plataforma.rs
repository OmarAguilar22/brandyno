//! Construcción de WebViews y diferencias entre Windows, macOS y Linux.

use crate::perfil::incognito;
use std::path::PathBuf;
use tao::window::Window;
use wry::{WebView, WebViewBuilder};

/// Windows: extensiones de Chrome desempaquetadas en una carpeta `extensiones` junto al ejecutable.
/// No en %APPDATA%: ahí cualquier programa del usuario (malware incluido, sin ser admin) podría
/// meter una extensión que lea todas las páginas. Instalado en Program Files, solo un administrador
/// puede escribirla. Si no existe, no se cargan extensiones.
/// shortcut: no se verifica firma ni lista de IDs permitidos; añadirlo antes de un despliegue corporativo.
#[cfg(target_os = "windows")]
pub fn carpeta_extensiones() -> Option<PathBuf> {
    let ruta = std::env::current_exe().ok()?.parent()?.join("extensiones");
    ruta.is_dir().then_some(ruta)
}

#[cfg(not(target_os = "windows"))]
pub fn carpeta_extensiones() -> Option<PathBuf> {
    None // WKWebView y WebKitGTK no soportan extensiones de Chrome
}

/// WebView2 exige el mismo ajuste de extensiones en todos los WebViews de un perfil:
/// todos las habilitan; solo la barra pasa la carpeta para instalarlas.
pub fn con_extensiones<'a>(builder: WebViewBuilder<'a>, carpeta: Option<&PathBuf>) -> WebViewBuilder<'a> {
    #[cfg(target_os = "windows")]
    {
        use wry::WebViewBuilderExtWindows;
        // Argumentos propios: los de wry por defecto desactivan SmartScreen (antiphishing/antimalware).
        // Iguales en todos los WebViews: WebView2 lo exige dentro de un mismo perfil.
        let builder = builder
            .with_additional_browser_args("--disable-features=msWebOOUI,msPdfOOUI")
            .with_browser_extensions_enabled(true);
        match carpeta {
            Some(c) => builder.with_extensions_path(c),
            None => builder,
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = carpeta;
        builder
    }
}

/// macOS no usa carpetas de datos: cada perfil es un almacén de datos con identificador fijo
/// derivado del nombre (requiere macOS 14; en versiones anteriores wry usa el almacén común).
pub fn con_perfil(builder: WebViewBuilder<'_>) -> WebViewBuilder<'_> {
    #[cfg(target_os = "macos")]
    use crate::perfil::{id_perfil, perfil};
    let builder = builder.with_incognito(incognito());
    #[cfg(target_os = "macos")]
    if !perfil().is_empty() && !incognito() {
        use wry::WebViewBuilderExtMacOS;
        return builder.with_data_store_identifier(id_perfil(perfil()));
    }
    builder
}

/// Emergente: el motor exige que comparta entorno (Windows), configuración (macOS) o vista relacionada
/// (Linux) con la página que la abre; así queda enlazada a ella por window.opener.
pub fn con_opener(builder: WebViewBuilder<'_>, opener: wry::NewWindowOpener) -> WebViewBuilder<'_> {
    #[cfg(target_os = "windows")]
    return wry::WebViewBuilderExtWindows::with_environment(builder, opener.environment);
    #[cfg(target_os = "macos")]
    return wry::WebViewBuilderExtMacOS::with_webview_configuration(builder, opener.target_configuration);
    #[cfg(target_os = "linux")]
    return wry::WebViewBuilderExtUnix::with_related_view(builder, opener.webview);
}

/// Respuesta que entrega al motor el WebView ya creado para la emergente.
pub fn nativo(w: &WebView) -> wry::NewWindowResponse {
    #[cfg(target_os = "windows")]
    return wry::NewWindowResponse::Create { webview: wry::WebViewExtWindows::webview(w) };
    #[cfg(target_os = "macos")]
    return wry::NewWindowResponse::Create { webview: wry::WebViewExtMacOS::webview(w).into_super() };
    #[cfg(target_os = "linux")]
    return wry::NewWindowResponse::Create { webview: wry::WebViewExtUnix::webview(w) };
}

pub fn construir<'a>(
    builder: WebViewBuilder<'a>,
    window: &'a Window,
    #[cfg(target_os = "linux")] contenedor: &'a gtk::Fixed,
) -> wry::Result<WebView> {
    #[cfg(not(target_os = "linux"))]
    return builder.build_as_child(window);

    #[cfg(target_os = "linux")]
    {
        use wry::WebViewBuilderExtUnix;
        let _ = window;
        builder.build_gtk(contenedor)
    }
}

/// macOS: sin menú Editar, WKWebView no recibe Cmd+C/V/X/A/Z, y sin menú App no hay Cmd+Q.
#[cfg(target_os = "macos")]
pub fn menu_macos() -> muda::Menu {
    use muda::{Menu, PredefinedMenuItem as P, Submenu};
    let app = Submenu::with_items("Brandino", true, &[&P::quit(None)]).unwrap();
    let editar = Submenu::with_items(
        "Editar",
        true,
        &[
            &P::undo(None),
            &P::redo(None),
            &P::separator(),
            &P::cut(None),
            &P::copy(None),
            &P::paste(None),
            &P::select_all(None),
        ],
    )
    .unwrap();
    let menu = Menu::with_items(&[&app, &editar]).unwrap();
    menu.init_for_nsapp();
    menu
}
