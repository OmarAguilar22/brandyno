//! Utilidades puras de URLs y texto: normalizar, origen, descargas, sugerencias.

use crate::nav::INICIO;
use serde_json::Value;
use std::path::PathBuf;

/// JSON incrustable en <script>: '<' escapado impide que un texto con "</script>" cierre el script.
pub fn json_en_script(v: &Value) -> String {
    v.to_string().replace('<', "\\u003c")
}

/// Misma esquema y host (http/https). Lo demás (about:, data:…) nunca cuenta como mismo origen.
pub fn url_mismo_origen(a: &str, b: &str) -> bool {
    origen(a).is_some_and(|o| Some(o) == origen(b))
}

/// "https://host/" de una URL http/https.
pub fn origen(url: &str) -> Option<String> {
    let (esquema, resto) = url.split_once("://")?;
    let host = resto.split(['/', '?', '#']).next().unwrap_or("");
    (matches!(esquema, "http" | "https") && !host.is_empty()).then(|| format!("{esquema}://{host}/"))
}

/// La barra muestra vacías nuestras páginas, como hace Chrome con la nueva pestaña.
pub fn url_visible(url: &str) -> &str {
    if url.starts_with(INICIO) { "" } else { url }
}

/// Formato OpenSearch: ["consulta", ["sugerencia1", ...], ...]. Como mucho 8, de 200 caracteres.
pub fn leer_sugerencias(texto: &str) -> Vec<String> {
    let v: Value = serde_json::from_str(texto).unwrap_or_default();
    v[1].as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|s| s.chars().filter(|c| !c.is_control()).take(200).collect())
        .take(8)
        .collect()
}

/// Descargas: cualquier tipo de archivo (ejecutables incluidos; en Windows SmartScreen los revisa),
/// pero solo desde http/https o blob: de una página https. data:, file: y demás se bloquean.
/// El archivo va a la carpeta que propone el motor.
pub fn descarga_permitida(origen: &str, destino: &mut PathBuf) -> bool {
    let permitida = origen.starts_with("https://") || origen.starts_with("http://") || origen.starts_with("blob:https://");
    if !permitida {
        eprintln!("descarga bloqueada: {origen} -> {}", destino.display());
    }
    permitida
}

/// URL completa tal cual; algo con forma de dominio gana https://; el resto se busca con
/// la plantilla del buscador elegido (%s = consulta codificada).
pub fn normalizar(entrada: &str, buscador: &str) -> String {
    let s = entrada.trim().trim_matches('"'); // "Copiar como ruta de acceso" del Explorador añade comillas
    if let Some(url) = ruta_a_url(s) {
        return url;
    }
    let parece_dominio = !s.contains(char::is_whitespace) && (s.contains('.') || s.starts_with("localhost"));
    if s.contains("://") || s.starts_with("about:") {
        s.to_string()
    } else if parece_dominio {
        format!("https://{s}")
    } else {
        buscador.replace("%s", &codificar(s))
    }
}

/// Codificación de formulario (application/x-www-form-urlencoded) para la consulta.
pub fn codificar(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            b' ' => "+".to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Ruta local absoluta ("C:\x\a.pdf" o "/home/x/a.pdf") como URL file:///; None si no lo es.
pub fn ruta_a_url(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let windows = b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/');
    if !windows && !s.starts_with('/') {
        return None;
    }
    let mut url = String::from(if windows { "file:///" } else { "file://" });
    for c in s.chars() {
        match c {
            '\\' => url.push('/'),
            ' ' | '%' | '#' | '?' => url.push_str(&format!("%{:02X}", c as u32)),
            c => url.push(c),
        }
    }
    Some(url)
}

/// Al terminar bien la descarga de un PDF: su URL file:/// para abrirlo en el visor del motor.
pub fn abrir_tras_descarga(ruta: Option<&std::path::Path>, ok: bool) -> Option<String> {
    let ruta = ruta.filter(|r| ok && r.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")))?;
    ruta_a_url(ruta.to_str()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::PathBuf;

    const DDG: &str = "https://duckduckgo.com/?q=%s";

    #[test]
    fn normaliza_urls() {
        assert_eq!(normalizar("example.com", DDG), "https://example.com");
        assert_eq!(normalizar("  rust-lang.org/learn ", DDG), "https://rust-lang.org/learn");
        assert_eq!(normalizar("http://localhost:8080", DDG), "http://localhost:8080");
        assert_eq!(normalizar("about:blank", DDG), "about:blank");
        assert_eq!(normalizar(r#""C:\Users\Ana Paz\Downloads\a#1.pdf""#, DDG), "file:///C:/Users/Ana%20Paz/Downloads/a%231.pdf");
        assert_eq!(normalizar("/home/ana/a.pdf", DDG), "file:///home/ana/a.pdf");
        assert_eq!(normalizar("localhost:3000", DDG), "https://localhost:3000");
        assert_eq!(normalizar("rust lang", DDG), "https://duckduckgo.com/?q=rust+lang");
        assert_eq!(normalizar("clima", "https://www.google.com/search?q=%s&hl=es"), "https://www.google.com/search?q=clima&hl=es");
        assert_eq!(normalizar("¿qué & cómo?", DDG), "https://duckduckgo.com/?q=%C2%BFqu%C3%A9+%26+c%C3%B3mo%3F");
    }

    #[test]
    fn url_de_spa_solo_del_mismo_origen() {
        let yt = "https://www.youtube.com/results?search_query=x";
        assert!(url_mismo_origen("https://www.youtube.com/watch?v=1", yt));
        assert!(!url_mismo_origen("https://evil.com/watch", yt));
        assert!(!url_mismo_origen("https://www.youtube.com@evil.com/", yt));
        assert!(!url_mismo_origen("http://www.youtube.com/", yt));
        assert!(!url_mismo_origen("about:blank", "about:blank"));
    }

    #[test]
    fn escape_js_de_texto() {
        // URLs y títulos viajan a la barra como literal JS vía {:?}; comillas y barras quedan escapadas.
        let t = r#"x"); alert(1); ("\"#;
        assert_eq!(format!("{t:?}"), r#""x\"); alert(1); (\"\\""#);
        // En <script>, un texto con </script> no puede cerrar la etiqueta.
        assert!(!json_en_script(&json!(["</script><script>alert(1)"])).contains("</"));
    }

    #[test]
    fn descargas_bloqueadas() {
        let ok = |o: &str, f: &str| descarga_permitida(o, &mut PathBuf::from(f));
        assert!(ok("https://x.com/a.pdf", "C:/Descargas/a.pdf"));
        assert!(ok("blob:https://x.com/1", "C:/Descargas/informe.xlsx"));
        assert!(ok("https://x.com/setup.exe", "C:/Descargas/setup.exe"));
        assert!(ok("https://x.com/a.msi", "C:/Descargas/a.msi"));
        assert!(!ok("data:text/plain,hola", "C:/Descargas/hola.txt"));
        assert!(!ok("file:///C:/a.txt", "C:/Descargas/a.txt"));
    }

    #[test]
    fn pdf_descargado_se_abre() {
        let abrir = |r: &str, ok| abrir_tras_descarga(Some(std::path::Path::new(r)), ok);
        assert_eq!(abrir(r"C:\Descargas\a.PDF", true).as_deref(), Some("file:///C:/Descargas/a.PDF"));
        assert_eq!(abrir(r"C:\Descargas\a.pdf", false), None);
        assert_eq!(abrir(r"C:\Descargas\a.exe", true), None);
        assert_eq!(abrir_tras_descarga(None, true), None);
    }
}
