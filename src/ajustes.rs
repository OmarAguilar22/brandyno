//! Ajustes del usuario (buscadores, idioma, tema) e idiomas de la interfaz.

use crate::perfil::{ruta_datos, ruta_global};
use serde_json::{Value, json};

// Idiomas incluidos; el usuario añade más copiando <código>.json en la carpeta "idiomas".
pub const IDIOMAS: [(&str, &str); 2] = [("es", include_str!("idiomas/es.json")), ("en", include_str!("idiomas/en.json"))];

pub const MAX_IDIOMA: u64 = 256 * 1024;

pub const MAX_BUSCADORES: usize = 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Buscador {
    pub nombre: String,
    pub url: String,     // con %s donde va la consulta
    pub sugerir: String, // "" = sin sugerencias; respuesta en formato OpenSearch ["q", ["s1", ...]]
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ajustes {
    pub buscadores: Vec<Buscador>,
    pub buscador: usize,
    pub sugerencias: bool,
    pub idioma: String, // "auto" o un código de idioma
    pub oscuro: bool,   // interfaz de Brandino en oscuro
    pub modo_dark: bool, // oscurecer las páginas web (como Dark Reader)
}

impl Default for Ajustes {
    fn default() -> Self {
        let b = |nombre: &str, url: &str, sugerir: &str| Buscador {
            nombre: nombre.into(),
            url: url.into(),
            sugerir: sugerir.into(),
        };
        Ajustes {
            buscadores: vec![
                b("DuckDuckGo", "https://duckduckgo.com/?q=%s", "https://duckduckgo.com/ac/?q=%s&type=list"),
                b("Google", "https://www.google.com/search?q=%s", "https://suggestqueries.google.com/complete/search?client=firefox&q=%s"),
                b("Bing", "https://www.bing.com/search?q=%s", "https://www.bing.com/osjson.aspx?query=%s"),
                b("Brave Search", "https://search.brave.com/search?q=%s", "https://search.brave.com/api/suggest?q=%s"),
            ],
            buscador: 0,
            sugerencias: false, // envía lo que se escribe a un tercero: solo si el usuario lo activa
            idioma: "auto".into(),
            oscuro: false,
            modo_dark: false,
        }
    }
}

/// Archivo dañado o de otra versión: se usan los ajustes por defecto.
pub fn cargar_ajustes() -> Ajustes {
    ruta_datos("ajustes.json")
        .and_then(|r| std::fs::read_to_string(r).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .as_ref()
        .and_then(ajustes_desde)
        .unwrap_or_default()
}

pub fn ajustes_json(a: &Ajustes) -> Value {
    let buscadores: Vec<Value> = a
        .buscadores
        .iter()
        .map(|b| json!({ "nombre": b.nombre, "url": b.url, "sugerir": b.sugerir }))
        .collect();
    json!({ "buscadores": buscadores, "buscador": a.buscador, "sugerencias": a.sugerencias, "idioma": a.idioma,
        "oscuro": a.oscuro, "modo_dark": a.modo_dark })
}

/// Frontera de confianza: valida todo lo que llega de la página de ajustes o del disco.
pub fn ajustes_desde(v: &Value) -> Option<Ajustes> {
    let plantilla_ok = |s: &str| {
        s.starts_with("https://") // solo https: la consulta no viaja en claro
            && s.contains("%s")
            && s.len() <= 500
            && !s.chars().any(|c| c.is_whitespace() || c.is_control())
    };
    let buscadores: Vec<Buscador> = v["buscadores"]
        .as_array()?
        .iter()
        .map(|b| {
            let nombre = b["nombre"].as_str()?.trim();
            let url = b["url"].as_str()?;
            let sugerir = b["sugerir"].as_str().unwrap_or("");
            let ok = (1..=40).contains(&nombre.chars().count())
                && plantilla_ok(url)
                && (sugerir.is_empty() || plantilla_ok(sugerir));
            ok.then(|| Buscador { nombre: nombre.into(), url: url.into(), sugerir: sugerir.into() })
        })
        .collect::<Option<_>>()?;
    let buscador = v["buscador"].as_u64()? as usize;
    let idioma = v["idioma"].as_str()?;
    let idioma_ok = idioma == "auto" || codigo_idioma_valido(idioma);
    (!buscadores.is_empty() && buscadores.len() <= MAX_BUSCADORES && buscador < buscadores.len() && idioma_ok).then(
        || Ajustes {
            buscadores,
            buscador,
            sugerencias: v["sugerencias"].as_bool().unwrap_or(false),
            idioma: idioma.into(),
            oscuro: v["oscuro"].as_bool().unwrap_or(false),
            modo_dark: v["modo_dark"].as_bool().unwrap_or(false),
        },
    )
}

pub fn codigo_idioma_valido(c: &str) -> bool {
    (2..=12).contains(&c.len()) && c.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Idiomas incluidos + los .json de la carpeta común "idiomas" (que se crea si falta).
/// Devuelve {código: {clave: texto}} y la ruta de esa carpeta para mostrarla en ajustes.
pub fn cargar_idiomas() -> (Value, String) {
    let mut idiomas = serde_json::Map::new();
    for (codigo, texto) in IDIOMAS {
        if let Some(d) = diccionario(texto) {
            idiomas.insert(codigo.into(), d);
        }
    }
    let carpeta = ruta_global("idiomas");
    if let Some(c) = &carpeta {
        let _ = std::fs::create_dir_all(c);
    }
    for entrada in carpeta.iter().filter_map(|c| std::fs::read_dir(c).ok()).flatten().flatten() {
        let ruta = entrada.path();
        let Some(codigo) = ruta.file_stem().and_then(|s| s.to_str()).filter(|c| codigo_idioma_valido(c)) else { continue };
        if ruta.extension().is_none_or(|e| e != "json") || entrada.metadata().map_or(true, |m| m.len() > MAX_IDIOMA) {
            continue;
        }
        match std::fs::read_to_string(&ruta).ok().as_deref().and_then(diccionario) {
            Some(d) => {
                idiomas.insert(codigo.into(), d);
            }
            None => eprintln!("idioma ignorado (no es un objeto JSON de textos): {}", ruta.display()),
        }
    }
    (Value::Object(idiomas), carpeta.map(|c| c.display().to_string()).unwrap_or_default())
}

/// Un archivo de idioma es un objeto JSON plano {clave: texto}; cualquier otra cosa se rechaza.
pub fn diccionario(texto: &str) -> Option<Value> {
    let v: Value = serde_json::from_str(texto).ok()?;
    v.as_object()?.values().all(Value::is_string).then_some(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scripts::modo_dark_js;
    use serde_json::{Value, json};

    #[test]
    fn buscadores_solo_https_y_sin_sugerencias_por_defecto() {
        let a = Ajustes::default();
        assert!(!a.sugerencias);
        assert!(a.buscadores.iter().all(|b| b.url.starts_with("https://")));
        let mut v = ajustes_json(&a);
        v["buscadores"][0]["url"] = json!("http://inseguro.com/?q=%s");
        assert!(ajustes_desde(&v).is_none());
    }

    #[test]
    fn ajustes_validados() {
        let d = Ajustes::default();
        assert_eq!(ajustes_desde(&ajustes_json(&d)), Some(d.clone())); // ida y vuelta
        let oscuro = Ajustes { oscuro: true, modo_dark: true, ..d.clone() };
        assert_eq!(ajustes_desde(&ajustes_json(&oscuro)), Some(oscuro));
        assert!(modo_dark_js(true).contains("if (!true) return") && modo_dark_js(false).contains("if (!false) return"));
        let mut v = ajustes_json(&d);
        v["buscadores"][0]["url"] = json!("javascript:alert(1)//%s");
        assert_eq!(ajustes_desde(&v), None);
        let mut v = ajustes_json(&d);
        v["buscadores"][0]["url"] = json!("https://sin-consulta.com/");
        assert_eq!(ajustes_desde(&v), None);
        let mut v = ajustes_json(&d);
        v["buscador"] = json!(99);
        assert_eq!(ajustes_desde(&v), None);
        let mut v = ajustes_json(&d);
        v["buscadores"] = json!([]);
        assert_eq!(ajustes_desde(&v), None);
        let mut v = ajustes_json(&d);
        v["idioma"] = json!("../../x");
        assert_eq!(ajustes_desde(&v), None);
        let mut v = ajustes_json(&d);
        v["buscadores"][0]["sugerir"] = json!("");
        assert!(ajustes_desde(&v).is_some()); // sin sugerencias es válido
    }

    #[test]
    fn idiomas_incluidos_completos() {
        // Cada idioma incluido tiene exactamente las mismas claves que el español base.
        let es = diccionario(IDIOMAS[0].1).unwrap();
        for (codigo, texto) in IDIOMAS {
            let d = diccionario(texto).unwrap_or_else(|| panic!("{codigo}.json no es válido"));
            let claves = |v: &Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
            assert_eq!(claves(&d), claves(&es), "{codigo}.json");
        }
        assert!(diccionario(r#"{"a": 1}"#).is_none());
        assert!(diccionario("[]").is_none());
    }
}
