//! Páginas propias servidas por el protocolo "nav".

use crate::ajustes::{ajustes_json, cargar_ajustes, cargar_idiomas};
use crate::almacen::{MAX_AVATAR, cargar_imagen, fondo_valido};
use crate::app::barra::I18N_JS;
use crate::favoritos::cargar_favoritos;
use crate::historial::{cargar_visitas, sitios_mas_usados};
use crate::perfil::{incognito, listar_perfiles, perfil, ruta_datos};
use crate::urls::json_en_script;
use serde_json::json;

// Páginas propias servidas por el protocolo "nav". wry lo expone como
// http://nav.localhost en Windows (WebView2) y nav://localhost en macOS/Linux.
#[cfg(target_os = "windows")]
pub const INICIO: &str = "http://nav.localhost/";

#[cfg(not(target_os = "windows"))]
pub const INICIO: &str = "nav://localhost/";

pub const INICIO_HTML: &str = include_str!("inicio.html");

pub const AJUSTES_HTML: &str = include_str!("ajustes.html");

// Páginas propias: la única red permitida es Picsum, para la galería de fondos (y solo cuando se abre).
// Picsum redirige cada imagen a fastly.picsum.photos, por eso los dos hosts en img-src.
pub const CSP_PROPIA: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob: https://picsum.photos https://fastly.picsum.photos; connect-src https://picsum.photos; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";

/// Inicio y ajustes, generados en cada carga desde el disco: el handler no comparte estado
/// con App, y cada página solo ocupa memoria mientras se ve.
pub fn pagina_nav(ruta: &str) -> wry::http::Response<std::borrow::Cow<'static, [u8]>> {
    let ajustes = cargar_ajustes();
    let (idiomas, carpeta_idiomas) = cargar_idiomas();
    let html = if ruta == "/ajustes" {
        let favoritos: Vec<[String; 2]> = cargar_favoritos().into_iter().map(|(t, u)| [t, u]).collect();
        let datos = json!({
            "ajustes": ajustes_json(&ajustes),
            "idiomas": idiomas,
            "carpeta_idiomas": carpeta_idiomas,
            "favoritos": favoritos,
            "claves": crate::claves::cargar(), // solo (origen, usuario): cada contraseña se pide aparte
            "importables": crate::importar::disponibles(),
            "perfiles": listar_perfiles(),
            "perfil": perfil(),
            "avatar": cargar_imagen("avatar.txt", MAX_AVATAR),
            "incognito": incognito(),
        });
        AJUSTES_HTML.replace("/*I18N*/", I18N_JS).replace("/*DATOS*/", &json_en_script(&datos))
    } else {
        let datos = json!({
            "sitios": sitios_mas_usados(&cargar_visitas()),
            "ajustes": ajustes_json(&ajustes),
            "idiomas": idiomas,
        });
        let fondo = ruta_datos("fondo.txt")
            .and_then(|r| std::fs::read_to_string(r).ok())
            .filter(|d| fondo_valido(d))
            .map(|d| format!(r#"body{{background-image:url("{d}")}}"#))
            .unwrap_or_default();
        INICIO_HTML
            .replace("/*I18N*/", I18N_JS)
            .replace("/*DATOS*/", &json_en_script(&datos))
            .replace("/*FONDO*/", &fondo)
    };
    wry::http::Response::builder()
        .header("Content-Type", "text/html; charset=utf-8")
        // Páginas propias: sin incrustarse y sin cargar nada de fuera salvo la galería (ver CSP_PROPIA).
        .header("Content-Security-Policy", CSP_PROPIA)
        .body(html.into_bytes().into())
        .unwrap()
}
