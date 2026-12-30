//! Bloqueo de anuncios en macOS y Linux: WKWebView y WebKitGTK no cargan extensiones de Chrome,
//! pero sí listas de bloqueo con el formato de Safari ("content rule lists"). Aquí se convierten las
//! reglas declarativeNetRequest de la misma carpeta de uBlock Origin Lite que usa Windows; el motor
//! las compila una vez, las guarda en disco y las vuelve a abrir al arrancar sin coste de conversión.

use serde_json::{Map, Value, json};

/// Límite de reglas por lista que impone WebKit.
const MAX_REGLAS: usize = 150_000;
/// `||dominio`: cualquier esquema y cualquier subdominio.
const PREFIJO_DOMINIO: &str = r"^[^:]+://+([^:/]+\.)?";
/// `^` de las reglas: cualquier carácter que no sea letra, dígito ni `_ . % -`.
const SEPARADOR: &str = "[^a-zA-Z0-9_.%-]";

/// Convierte los rulesets DNR de uBOL a una sola lista WebKit (JSON) y dice cuántas reglas omitió.
/// Una sola lista porque las excepciones (ignore-previous-rules) solo anulan reglas de su lista.
pub fn convertir(conjuntos: &[Value]) -> (String, usize) {
    let (mut bloqueos, mut excepciones, mut omitidas) = (Vec::new(), Vec::new(), 0);
    for regla in conjuntos.iter().filter_map(Value::as_array).flatten() {
        let destino = match regla["action"]["type"].as_str() {
            Some("block") => &mut bloqueos,
            Some("allow" | "allowAllRequests") => &mut excepciones,
            _ => {
                omitidas += 1; // redirect/modifyHeaders/upgradeScheme: WebKit no los tiene
                continue;
            }
        };
        if !convertir_regla(&regla["condition"], destino) {
            omitidas += 1;
        }
    }
    // shortcut: si se pasa del límite se recortan bloqueos del final; con las listas por defecto
    // de uBOL salen ~120k. Upgrade: repartir en varias listas si se activan más rulesets.
    let cabe = MAX_REGLAS.saturating_sub(excepciones.len());
    if bloqueos.len() > cabe {
        omitidas += bloqueos.len() - cabe;
        bloqueos.truncate(cabe);
    }
    let accion = |tipo| json!({ "type": tipo });
    let reglas: Vec<Value> = bloqueos
        .into_iter()
        .map(|t| json!({ "trigger": t, "action": accion("block") }))
        .chain(excepciones.into_iter().map(|t| json!({ "trigger": t, "action": accion("ignore-previous-rules") })))
        .collect();
    (Value::Array(reglas).to_string(), omitidas)
}

/// Añade a `destino` un trigger por URL que cubre la condición; false si WebKit no puede expresarla.
fn convertir_regla(c: &Value, destino: &mut Vec<Map<String, Value>>) -> bool {
    const SIN_EQUIVALENTE: [&str; 7] = [
        "regexFilter", "requestMethods", "excludedRequestMethods", "responseHeaders",
        "excludedResponseHeaders", "excludedRequestDomains", "tabIds",
    ];
    if SIN_EQUIVALENTE.iter().any(|k| c.get(*k).is_some()) {
        return false;
    }
    let mut trigger = Map::new();
    match tipos(c) {
        Some(t) if t.is_empty() => return false,
        Some(t) => { trigger.insert("resource-type".into(), json!(t)); }
        None => {}
    }
    match c["domainType"].as_str() {
        Some("thirdParty") => { trigger.insert("load-type".into(), json!(["third-party"])); }
        Some("firstParty") => { trigger.insert("load-type".into(), json!(["first-party"])); }
        _ => {}
    }
    // Las reglas DNR filtran por el sitio que hace la petición; en WebKit eso es if/unless-domain.
    match (dominios(&c["initiatorDomains"]), dominios(&c["excludedInitiatorDomains"])) {
        (Some(_), Some(_)) | (Some(None), _) | (_, Some(None)) => return false, // ambos, o no ASCII
        (Some(Some(d)), None) => { trigger.insert("if-domain".into(), json!(d)); }
        (None, Some(Some(d))) => { trigger.insert("unless-domain".into(), json!(d)); }
        (None, None) => {}
    }
    let filtros: Vec<String> = match (c["urlFilter"].as_str(), c["requestDomains"].as_array()) {
        (Some(_), Some(_)) => return false,
        (Some(f), None) => match url_filter(f) {
            Some(f) => vec![f],
            None => return false,
        },
        (None, Some(ds)) => {
            let ds: Option<Vec<String>> = ds
                .iter()
                .map(|d| d.as_str().filter(|d| d.is_ascii()).map(|d| format!("{PREFIJO_DOMINIO}{}[:/]", escapar(d))))
                .collect();
            match ds {
                Some(ds) => ds,
                None => return false,
            }
        }
        (None, None) => vec![".*".into()],
    };
    for f in filtros {
        let mut t = trigger.clone();
        t.insert("url-filter".into(), Value::String(f));
        destino.push(t);
    }
    true
}

/// Tipos WebKit de la regla. None = sin restricción explícita.
fn tipos(c: &Value) -> Option<Vec<&'static str>> {
    const TODOS: [&str; 13] = [
        "main_frame", "sub_frame", "stylesheet", "script", "image", "font", "object",
        "xmlhttprequest", "ping", "csp_report", "media", "websocket", "other",
    ];
    let nombres = |v: &Value| -> Vec<String> {
        v.as_array().into_iter().flatten().filter_map(|t| t.as_str().map(String::from)).collect()
    };
    let dnr: Vec<String> = if c.get("resourceTypes").is_some() {
        nombres(&c["resourceTypes"])
    } else if c.get("excludedResourceTypes").is_some() {
        let fuera = nombres(&c["excludedResourceTypes"]);
        TODOS.iter().map(|t| t.to_string()).filter(|t| !fuera.contains(t)).collect()
    } else {
        // DNR sin tipos excluye main_frame. WebKit no separa marco principal de iframes en "document",
        // así que se deja fuera "document": nunca bloquea navegar a una página (shortcut: tampoco
        // iframes de anuncios genéricos; casi todos caen igual por su script o su dominio).
        TODOS.iter().filter(|t| !t.ends_with("_frame")).map(|t| t.to_string()).collect()
    };
    let mut t: Vec<&'static str> = dnr
        .iter()
        .map(|t| match t.as_str() {
            "main_frame" | "sub_frame" => "document",
            "stylesheet" => "style-sheet",
            "script" => "script",
            "image" => "image",
            "font" => "font",
            "media" => "media",
            "ping" | "csp_report" => "ping",
            _ => "raw", // xmlhttprequest, websocket, object, other...: "raw" existe en todo WebKit
        })
        .collect();
    t.sort_unstable();
    t.dedup();
    Some(t)
}

/// Some(Some(lista)) si hay dominios ASCII; Some(None) si alguno no lo es; None si no hay campo.
fn dominios(v: &Value) -> Option<Option<Vec<String>>> {
    let lista = v.as_array()?;
    Some(
        lista
            .iter()
            .map(|d| d.as_str().filter(|d| d.is_ascii()).map(|d| format!("*{}", d.to_ascii_lowercase())))
            .collect(),
    )
}

/// Sintaxis urlFilter de DNR (`||`, `|`, `*`, `^`) a la regex reducida que acepta WebKit.
fn url_filter(f: &str) -> Option<String> {
    if !f.is_ascii() || f.is_empty() {
        return None;
    }
    let mut regex = String::new();
    let mut cuerpo = f;
    if let Some(r) = cuerpo.strip_prefix("||") {
        regex.push_str(PREFIJO_DOMINIO);
        cuerpo = r;
    } else if let Some(r) = cuerpo.strip_prefix('|') {
        regex.push('^');
        cuerpo = r;
    }
    let (cuerpo, anclado) = match cuerpo.strip_suffix('|') {
        Some(r) => (r, true),
        None => (cuerpo, false),
    };
    // Un `^` final también acepta el fin de la URL: WebKit no tiene alternancia, se usa un grupo opcional.
    let (cuerpo, fin) = match cuerpo.strip_suffix('^') {
        Some(r) if anclado => (r, format!("{SEPARADOR}?$")),
        Some(r) => (r, format!("({SEPARADOR}.*)?$")),
        None if anclado => (cuerpo, "$".to_string()),
        None => (cuerpo, String::new()),
    };
    for ch in cuerpo.chars() {
        match ch {
            '*' => regex.push_str(".*"),
            '^' => regex.push_str(SEPARADOR),
            _ => regex.push_str(&escapar(&ch.to_string())),
        }
    }
    regex.push_str(&fin);
    if regex.is_empty() { None } else { Some(regex) }
}

fn escapar(s: &str) -> String {
    s.chars()
        .flat_map(|c| {
            let especial = matches!(c, '.' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '\\' | '$' | '|' | '^' | '*');
            especial.then_some('\\').into_iter().chain(std::iter::once(c))
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Integración con la app (solo macOS/Linux).

#[cfg(not(target_os = "windows"))]
pub use motor::{Filtro, aplicar};

#[cfg(not(target_os = "windows"))]
pub type Ranura = std::rc::Rc<std::cell::RefCell<Option<Filtro>>>;

/// Busca la lista ya compilada para esta versión de uBOL; si no existe, la convierte en un hilo
/// aparte (la UI no se congela) y la manda a compilar con Evento::FiltroJson.
#[cfg(not(target_os = "windows"))]
pub fn iniciar(proxy: tao::event_loop::EventLoopProxy<crate::app::Evento>, ranura: Ranura) {
    if crate::extensiones::desactivadas().iter().any(|d| d == "ubol-webkit") {
        return; // desactivado en el gestor de extensiones
    }
    let Some(carpeta) = crate::perfil::ruta_global("extensiones").map(|r| r.join("ubol")) else { return };
    let manifiesto = match leer_json(&carpeta.join("manifest.json")) {
        Ok(m) => m,
        Err(_) => return, // sin uBOL instalado: navegador sin bloqueo, como antes
    };
    let id = format!("ubol-{}", manifiesto["version"].as_str().unwrap_or("0"));
    let id_cb = id.clone();
    motor::cargar(&id, Box::new(move |r| match r {
        Ok(f) => {
            *ranura.borrow_mut() = Some(f);
            let _ = proxy.send_event(crate::app::Evento::FiltroListo);
        }
        Err(_) => {
            std::thread::spawn(move || match leer_rulesets(&carpeta, &manifiesto) {
                Ok(conjuntos) => {
                    let (json, omitidas) = convertir(&conjuntos);
                    eprintln!("uBOL: lista convertida, {omitidas} reglas sin equivalente en WebKit");
                    let _ = proxy.send_event(crate::app::Evento::FiltroJson(id_cb, json));
                }
                Err(e) => eprintln!("uBOL: no se pudieron leer las reglas: {e}"),
            });
        }
    }));
}

#[cfg(not(target_os = "windows"))]
pub fn compilar(id: &str, json: String, proxy: tao::event_loop::EventLoopProxy<crate::app::Evento>, ranura: Ranura) {
    motor::compilar(id, json, Box::new(move |r| match r {
        Ok(f) => {
            *ranura.borrow_mut() = Some(f);
            let _ = proxy.send_event(crate::app::Evento::FiltroListo);
        }
        Err(e) => eprintln!("uBOL: WebKit rechazó la lista: {e}"),
    }));
}

#[cfg(not(target_os = "windows"))]
fn leer_json(ruta: &std::path::Path) -> Result<Value, String> {
    let texto = std::fs::read_to_string(ruta).map_err(|e| format!("{}: {e}", ruta.display()))?;
    serde_json::from_str(&texto).map_err(|e| format!("{}: {e}", ruta.display()))
}

/// Los rulesets activos por defecto, con la ruta que declara el manifiesto.
#[cfg(not(target_os = "windows"))]
fn leer_rulesets(carpeta: &std::path::Path, manifiesto: &Value) -> Result<Vec<Value>, String> {
    manifiesto["declarative_net_request"]["rule_resources"]
        .as_array()
        .ok_or("manifest sin rule_resources")?
        .iter()
        .filter(|r| r["enabled"].as_bool() == Some(true))
        .filter_map(|r| r["path"].as_str())
        .map(|p| leer_json(&carpeta.join(p.trim_start_matches('/'))))
        .collect()
}

#[cfg(not(target_os = "windows"))]
type Listo = Box<dyn FnOnce(Result<Filtro, String>)>;

#[cfg(target_os = "macos")]
mod motor {
    use super::Listo;
    use block2::RcBlock;
    use objc2::{MainThreadMarker, rc::Retained};
    use objc2_foundation::{NSError, NSString};
    use objc2_web_kit::{WKContentRuleList, WKContentRuleListStore};
    use std::cell::Cell;
    use wry::WebViewExtMacOS;

    pub struct Filtro(Retained<WKContentRuleList>);

    pub fn aplicar(w: &wry::WebView, f: &Filtro) {
        unsafe { w.manager().addContentRuleList(&f.0) };
    }

    fn almacen() -> Retained<WKContentRuleListStore> {
        let mtm = MainThreadMarker::new().expect("WebKit solo se usa desde el hilo principal");
        unsafe { WKContentRuleListStore::defaultStore(mtm) }.expect("WKContentRuleListStore no disponible")
    }

    /// WebKit llama al bloque en el hilo principal; Cell porque el bloque es Fn y `listo` FnOnce.
    fn bloque(listo: Listo) -> RcBlock<dyn Fn(*mut WKContentRuleList, *mut NSError)> {
        let listo = Cell::new(Some(listo));
        RcBlock::new(move |lista: *mut WKContentRuleList, error: *mut NSError| {
            let Some(listo) = listo.take() else { return };
            match unsafe { Retained::retain(lista) } {
                Some(l) => listo(Ok(Filtro(l))),
                None => listo(Err(unsafe { error.as_ref() }
                    .map_or("error desconocido".into(), |e| e.localizedDescription().to_string()))),
            }
        })
    }

    pub fn cargar(id: &str, listo: Listo) {
        let b = bloque(listo);
        unsafe {
            almacen().lookUpContentRuleListForIdentifier_completionHandler(Some(&NSString::from_str(id)), Some(&*b))
        };
    }

    pub fn compilar(id: &str, json: String, listo: Listo) {
        let b = bloque(listo);
        unsafe {
            almacen().compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
                Some(&NSString::from_str(id)),
                Some(&NSString::from_str(&json)),
                Some(&*b),
            )
        };
    }
}

#[cfg(target_os = "linux")]
mod motor {
    use super::Listo;
    use std::ffi::CString;
    use std::ptr;
    use webkit2gtk::{
        WebViewExt, ffi as wk,
        gio::ffi as gio,
        glib::{self, ffi as gl, gobject_ffi as go, translate::*},
    };
    use wry::WebViewExtUnix;

    pub struct Filtro(*mut wk::WebKitUserContentFilter);

    impl Drop for Filtro {
        fn drop(&mut self) {
            unsafe { wk::webkit_user_content_filter_unref(self.0) };
        }
    }

    pub fn aplicar(w: &wry::WebView, f: &Filtro) {
        if let Some(m) = w.webview().user_content_manager() {
            unsafe { wk::webkit_user_content_manager_add_filter(m.to_glib_none().0, f.0) };
        }
    }

    /// Guarda las listas compiladas en la carpeta de datos del navegador.
    fn almacen() -> Option<*mut wk::WebKitUserContentFilterStore> {
        let ruta = crate::perfil::ruta_global("filtros")?;
        let ruta = CString::new(ruta.to_str()?).ok()?;
        Some(unsafe { wk::webkit_user_content_filter_store_new(ruta.as_ptr()) })
    }

    type Fin = unsafe extern "C" fn(
        *mut wk::WebKitUserContentFilterStore,
        *mut gio::GAsyncResult,
        *mut *mut gl::GError,
    ) -> *mut wk::WebKitUserContentFilter;

    /// Contexto de la llamada asíncrona: cuál `_finish` usar y a quién avisar.
    struct Llamada(Fin, Listo);

    unsafe extern "C" fn terminado(origen: *mut go::GObject, res: *mut gio::GAsyncResult, datos: gl::gpointer) {
        let Llamada(fin, listo) = *unsafe { Box::from_raw(datos as *mut Llamada) };
        let mut error = ptr::null_mut();
        let filtro = unsafe { fin(origen as *mut _, res, &mut error) };
        unsafe { go::g_object_unref(origen) }; // la referencia creada en almacen()
        listo(if filtro.is_null() {
            Err(unsafe { glib::Error::from_glib_full(error) }.to_string())
        } else {
            Ok(Filtro(filtro))
        });
    }

    pub fn cargar(id: &str, listo: Listo) {
        let (Some(almacen), Ok(id)) = (almacen(), CString::new(id)) else {
            return listo(Err("sin carpeta de datos".into()));
        };
        let datos = Box::into_raw(Box::new(Llamada(wk::webkit_user_content_filter_store_load_finish, listo)));
        unsafe {
            wk::webkit_user_content_filter_store_load(almacen, id.as_ptr(), ptr::null_mut(), Some(terminado), datos.cast())
        };
    }

    pub fn compilar(id: &str, json: String, listo: Listo) {
        let (Some(almacen), Ok(id)) = (almacen(), CString::new(id)) else {
            return listo(Err("sin carpeta de datos".into()));
        };
        let bytes = glib::Bytes::from_owned(json.into_bytes());
        let datos = Box::into_raw(Box::new(Llamada(wk::webkit_user_content_filter_store_save_finish, listo)));
        unsafe {
            wk::webkit_user_content_filter_store_save(
                almacen,
                id.as_ptr(),
                ToGlibPtr::<*const gl::GBytes>::to_glib_none(&bytes).0 as *mut gl::GBytes,
                ptr::null_mut(),
                Some(terminado),
                datos.cast(),
            )
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn una(regla: Value) -> Vec<Value> {
        let (json, _) = convertir(&[json!([regla])]);
        serde_json::from_str::<Vec<Value>>(&json).unwrap()
    }

    #[test]
    fn url_filters() {
        assert_eq!(url_filter("||ads.com^").unwrap(), r"^[^:]+://+([^:/]+\.)?ads\.com([^a-zA-Z0-9_.%-].*)?$");
        assert_eq!(url_filter("|https://x.com/a|").unwrap(), r"^https://x\.com/a$");
        assert_eq!(url_filter("/banner/*/img^|").unwrap(), r"/banner/.*/img[^a-zA-Z0-9_.%-]?$");
        assert_eq!(url_filter("ad.js?v=1+2").unwrap(), r"ad\.js\?v=1\+2");
        assert_eq!(url_filter("a^b").unwrap(), "a[^a-zA-Z0-9_.%-]b");
        assert_eq!(url_filter("ñ"), None);
    }

    #[test]
    fn reglas() {
        let r = una(json!({"action":{"type":"block"},"condition":{"requestDomains":["a.com","b.net"],"domainType":"thirdParty"}}));
        assert_eq!(r.len(), 2);
        assert_eq!(r[1]["trigger"]["url-filter"], r"^[^:]+://+([^:/]+\.)?b\.net[:/]");
        assert_eq!(r[1]["trigger"]["load-type"], json!(["third-party"]));
        assert!(!r[0]["trigger"]["resource-type"].as_array().unwrap().contains(&json!("document")));

        let r = una(json!({"action":{"type":"block"},"condition":{"urlFilter":"||x.com^","resourceTypes":["sub_frame","xmlhttprequest","websocket"],"initiatorDomains":["Site.com"]}}));
        assert_eq!(r[0]["trigger"]["resource-type"], json!(["document", "raw"]));
        assert_eq!(r[0]["trigger"]["if-domain"], json!(["*site.com"]));

        let r = una(json!({"action":{"type":"block"},"condition":{"urlFilter":"x","excludedResourceTypes":["main_frame","sub_frame"]}}));
        assert!(!r[0]["trigger"]["resource-type"].as_array().unwrap().contains(&json!("document")));

        // sin equivalente: se omiten en vez de bloquear de más
        assert!(una(json!({"action":{"type":"redirect"},"condition":{"urlFilter":"x"}})).is_empty());
        assert!(una(json!({"action":{"type":"block"},"condition":{"urlFilter":"x","excludedRequestDomains":["a.com"]}})).is_empty());
        assert!(una(json!({"action":{"type":"block"},"condition":{"urlFilter":"x","initiatorDomains":["a.com"],"excludedInitiatorDomains":["b.a.com"]}})).is_empty());
    }

    #[test]
    fn excepciones_al_final() {
        let (json, omitidas) = convertir(&[json!([
            {"action":{"type":"allow"},"condition":{"urlFilter":"||ok.com^"}},
            {"action":{"type":"block"},"condition":{"urlFilter":"||ad.com^"}},
            {"action":{"type":"modifyHeaders"},"condition":{"urlFilter":"x"}}
        ])]);
        let r: Vec<Value> = serde_json::from_str(&json).unwrap();
        assert_eq!(omitidas, 1);
        assert_eq!(r[0]["action"]["type"], "block");
        assert_eq!(r[1]["action"]["type"], "ignore-previous-rules");
    }

    /// Con las reglas reales de uBOL: `cargo test -- --ignored ubol_real --nocapture`
    /// (UBOL = carpeta de la extensión; por defecto la de Windows).
    #[test]
    #[ignore]
    fn ubol_real() {
        let dir = std::env::var("UBOL").map(std::path::PathBuf::from).unwrap_or_else(|_| {
            std::path::PathBuf::from(std::env::var("APPDATA").unwrap()).join("brandino/extensiones/ubol")
        });
        let leer = |p: &std::path::Path| serde_json::from_str::<Value>(&std::fs::read_to_string(p).unwrap()).unwrap();
        let m = leer(&dir.join("manifest.json"));
        let conjuntos: Vec<Value> = m["declarative_net_request"]["rule_resources"]
            .as_array().unwrap().iter()
            .filter(|r| r["enabled"] == true)
            .map(|r| leer(&dir.join(r["path"].as_str().unwrap().trim_start_matches('/'))))
            .collect();
        let t = std::time::Instant::now();
        let (json, omitidas) = convertir(&conjuntos);
        let reglas: Vec<Value> = serde_json::from_str(&json).unwrap();
        println!("{} reglas WebKit, {omitidas} omitidas, {:.1} MB, {:?}", reglas.len(), json.len() as f64 / 1e6, t.elapsed());
        assert!(reglas.len() <= MAX_REGLAS);
        for r in &reglas {
            let f = r["trigger"]["url-filter"].as_str().unwrap();
            assert!(f.is_ascii() && !f.is_empty(), "{f}");
            // WebKit rechaza alternancia y cuantificadores {n}: comprobar que no se cuelan sin escapar
            let sin_escapes = f.replace(r"\\", "").replace(r"\|", "").replace(r"\{", "").replace(r"\}", "");
            assert!(!sin_escapes.contains(['|', '{', '}']), "{f}");
        }
    }
}
