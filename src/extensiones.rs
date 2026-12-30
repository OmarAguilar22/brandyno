//! Gestor de extensiones. Windows: las extensiones de Chrome instaladas en el perfil de WebView2
//! (listar, activar, desactivar). macOS/Linux: solo existe uBOL convertido a listas de WebKit
//! (filtros.rs), que se activa o desactiva para el próximo arranque.
//! Las desactivadas se recuerdan en <datos>/brandino/extensiones-desactivadas.txt (un id por línea):
//! wry vuelve a instalar la carpeta de extensiones en cada arranque y podría reactivarlas.

use serde_json::{Value, json};

pub fn desactivadas() -> Vec<String> {
    crate::perfil::ruta_global("extensiones-desactivadas.txt")
        .and_then(|r| std::fs::read_to_string(r).ok())
        .map(|t| t.lines().filter(|l| id_valido(l)).map(String::from).collect())
        .unwrap_or_default()
}

fn marcar(id: &str, activa: bool) {
    let mut lista = desactivadas();
    lista.retain(|x| x != id);
    if !activa {
        lista.push(id.to_string());
    }
    let escrito = crate::perfil::ruta_global("extensiones-desactivadas.txt")
        .ok_or_else(|| std::io::Error::other("sin carpeta de datos"))
        .and_then(|r| std::fs::write(r, lista.join("\n")));
    if let Err(e) = escrito {
        eprintln!("no se pudo guardar el estado de la extensión: {e}");
    }
}

/// Extensiones internas del runtime de WebView2 (portapapeles, visor de PDF): ni se listan ni se tocan.
const INTERNAS: [&str; 2] = ["dgiklkfkllikcanfonkcabmbdfmgleag", "mhjfbmdgcfjbbpaeojofohoefgiehjai"];

/// Ids de Chrome (32 letras a-p) y el id fijo de uBOL en WebKit: nada más llega al disco.
pub fn id_valido(id: &str) -> bool {
    id == UBOL_WEBKIT || (id.len() == 32 && id.bytes().all(|b| (b'a'..=b'p').contains(&b)) && !INTERNAS.contains(&id))
}
const UBOL_WEBKIT: &str = "ubol-webkit";

#[cfg(target_os = "windows")]
mod motor {
    use super::*;
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use webview2_com::{BrowserExtensionEnableCompletedHandler, ProfileGetBrowserExtensionsCompletedHandler, take_pwstr};
    use windows_core::{BOOL, Interface, PWSTR};
    use wry::WebViewExtWindows;

    /// Pide al perfil su lista de extensiones; `listo` corre en el hilo de la UI cuando llega.
    fn con_lista(w: &wry::WebView, listo: impl FnOnce(Vec<ICoreWebView2BrowserExtension>) + 'static) {
        let pedido = unsafe {
            w.webview().cast::<ICoreWebView2_13>().and_then(|v| v.Profile()).and_then(|p| p.cast::<ICoreWebView2Profile7>())
        }
        .and_then(|perfil| {
            let h = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |r, lista| {
                r?;
                let mut v = Vec::new();
                if let Some(lista) = lista {
                    let mut n = 0;
                    unsafe { lista.Count(&mut n)? };
                    for i in 0..n {
                        v.push(unsafe { lista.GetValueAtIndex(i)? });
                    }
                }
                listo(v);
                Ok(())
            }));
            unsafe { perfil.GetBrowserExtensions(&h) }
        });
        if let Err(e) = pedido {
            eprintln!("extensiones: {e}");
        }
    }

    fn datos(e: &ICoreWebView2BrowserExtension) -> Option<(String, String, bool)> {
        let (mut id, mut nombre, mut activa) = (PWSTR::null(), PWSTR::null(), BOOL(0));
        unsafe {
            e.Id(&mut id).ok()?;
            e.Name(&mut nombre).ok()?;
            e.IsEnabled(&mut activa).ok()?;
        }
        Some((take_pwstr(id), take_pwstr(nombre), activa.as_bool()))
    }

    pub fn listar(w: &wry::WebView, listo: impl FnOnce(Value) + 'static) {
        con_lista(w, move |v| {
            let lista: Vec<Value> = v
                .iter()
                .filter_map(datos)
                .filter(|(id, _, _)| id_valido(id))
                .map(|(id, nombre, activa)| json!({ "id": id, "nombre": nombre, "activa": activa }))
                .collect();
            listo(Value::Array(lista));
        });
    }

    /// Activa/desactiva y recuerda la decisión. `listo` recibe la lista actualizada.
    pub fn activar(w: &wry::WebView, id: String, activa: bool, listo: impl FnOnce() + 'static) {
        marcar(&id, activa);
        con_lista(w, move |v| {
            let Some(e) = v.into_iter().find(|e| datos(e).is_some_and(|d| d.0 == id)) else { return listo() };
            let h = BrowserExtensionEnableCompletedHandler::create(Box::new(move |r| {
                if let Err(e) = &r {
                    eprintln!("extensiones: no se pudo cambiar {id}: {e}");
                }
                listo();
                r
            }));
            if let Err(e) = unsafe { e.Enable(activa, &h) } {
                eprintln!("extensiones: {e}");
            }
        });
    }

    /// Al arrancar: wry acaba de reinstalar la carpeta; se vuelven a desactivar las que el usuario apagó.
    pub fn aplicar_desactivadas(w: &wry::WebView) {
        let apagar = desactivadas();
        if apagar.is_empty() {
            return;
        }
        con_lista(w, move |v| {
            for e in v {
                if datos(&e).is_some_and(|(id, _, activa)| activa && apagar.contains(&id)) {
                    let h = BrowserExtensionEnableCompletedHandler::create(Box::new(|r| r));
                    let _ = unsafe { e.Enable(false, &h) };
                }
            }
        });
    }
}

#[cfg(not(target_os = "windows"))]
mod motor {
    use super::*;

    /// uBOL (convertido a listas de WebKit) es la única "extensión" posible en WebKit.
    pub fn listar(_: &wry::WebView, listo: impl FnOnce(Value)) {
        let instalado = crate::perfil::ruta_global("extensiones").is_some_and(|r| r.join("ubol").join("manifest.json").is_file());
        let lista = if instalado {
            json!([{ "id": UBOL_WEBKIT, "nombre": "uBlock Origin Lite", "activa": !desactivadas().iter().any(|d| d == UBOL_WEBKIT), "reiniciar": true }])
        } else {
            json!([])
        };
        listo(lista);
    }

    pub fn activar(_: &wry::WebView, id: String, activa: bool, listo: impl FnOnce()) {
        marcar(&id, activa);
        listo();
    }

    pub fn aplicar_desactivadas(_: &wry::WebView) {}
}

pub use motor::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_de_extension() {
        assert!(id_valido("ddkjiahejlhfcafbddmgiahcphecmpfh")); // uBOL en Chrome
        assert!(id_valido(UBOL_WEBKIT));
        assert!(!id_valido("ddkjiahejlhfcafbddmgiahcphecmpfz")); // letra fuera de a-p
        assert!(!id_valido("../../x"));
        assert!(!id_valido(""));
        assert!(!id_valido(INTERNAS[1])); // visor de PDF del runtime
    }
}
