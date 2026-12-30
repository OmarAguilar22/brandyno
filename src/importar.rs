//! Importa los marcadores de otros navegadores instalados en el equipo (su perfil predeterminado).
//! Chrome, Edge y Brave guardan un JSON ("Bookmarks"); Firefox hace a diario una copia comprimida
//! (bookmarkbackups/*.jsonlz4), que se lee sin tocar su base de datos (bloqueada si Firefox está abierto).

use serde_json::Value;
use std::path::PathBuf;

const MAX_ARCHIVO: u64 = 64 * 1024 * 1024;

// (id, nombre, ruta desde la carpeta del usuario). En Firefox es la carpeta de perfiles.
#[cfg(target_os = "windows")]
const NAVEGADORES: [(&str, &str, &str); 4] = [
    ("chrome", "Google Chrome", "AppData/Local/Google/Chrome/User Data/Default/Bookmarks"),
    ("edge", "Microsoft Edge", "AppData/Local/Microsoft/Edge/User Data/Default/Bookmarks"),
    ("brave", "Brave", "AppData/Local/BraveSoftware/Brave-Browser/User Data/Default/Bookmarks"),
    ("firefox", "Firefox", "AppData/Roaming/Mozilla/Firefox/Profiles"),
];
#[cfg(target_os = "macos")]
const NAVEGADORES: [(&str, &str, &str); 4] = [
    ("chrome", "Google Chrome", "Library/Application Support/Google/Chrome/Default/Bookmarks"),
    ("edge", "Microsoft Edge", "Library/Application Support/Microsoft Edge/Default/Bookmarks"),
    ("brave", "Brave", "Library/Application Support/BraveSoftware/Brave-Browser/Default/Bookmarks"),
    ("firefox", "Firefox", "Library/Application Support/Firefox/Profiles"),
];
#[cfg(target_os = "linux")]
const NAVEGADORES: [(&str, &str, &str); 4] = [
    ("chrome", "Google Chrome", ".config/google-chrome/Default/Bookmarks"),
    ("edge", "Microsoft Edge", ".config/microsoft-edge/Default/Bookmarks"),
    ("brave", "Brave", ".config/BraveSoftware/Brave-Browser/Default/Bookmarks"),
    ("firefox", "Firefox", ".mozilla/firefox"),
];

fn ruta(id: &str) -> Option<PathBuf> {
    let casa = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
    let (_, _, rel) = NAVEGADORES.iter().find(|n| n.0 == id)?;
    Some(PathBuf::from(casa).join(rel))
}

/// [[id, nombre]] de los navegadores que hay en este equipo.
pub fn disponibles() -> Vec<[&'static str; 2]> {
    NAVEGADORES.iter().filter(|n| ruta(n.0).is_some_and(|r| r.exists())).map(|n| [n.0, n.1]).collect()
}

/// (título, url) de todos los marcadores http/https, en el orden del navegador de origen.
pub fn marcadores(id: &str) -> Option<Vec<(String, String)>> {
    let ruta = ruta(id)?;
    let archivo = if id == "firefox" { ultima_copia_firefox(&ruta)? } else { ruta };
    if std::fs::metadata(&archivo).ok()?.len() > MAX_ARCHIVO {
        return None;
    }
    let bytes = std::fs::read(&archivo).ok()?;
    let bytes = if id == "firefox" { mozlz4(&bytes)? } else { bytes };
    let mut lista = Vec::new();
    recorrer(&serde_json::from_slice(&bytes).ok()?, &mut lista);
    Some(lista)
}

/// La copia .jsonlz4 más reciente de entre todos los perfiles de Firefox.
fn ultima_copia_firefox(perfiles: &PathBuf) -> Option<PathBuf> {
    std::fs::read_dir(perfiles)
        .ok()?
        .flatten()
        .filter_map(|p| std::fs::read_dir(p.path().join("bookmarkbackups")).ok())
        .flatten()
        .flatten()
        .filter(|f| f.path().extension().is_some_and(|e| e == "jsonlz4"))
        .filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path())))
        .max()
        .map(|(_, ruta)| ruta)
}

/// Chromium: nodos {name, url}; Firefox: {title, uri}. Las carpetas se aplanan.
fn recorrer(v: &Value, lista: &mut Vec<(String, String)>) {
    match v {
        Value::Object(o) => {
            let url = o.get("url").or(o.get("uri")).and_then(Value::as_str);
            if let Some(u) = url.filter(|u| url_valida(u)) {
                let t = o.get("name").or(o.get("title")).and_then(Value::as_str).unwrap_or("");
                lista.push((t.to_string(), u.to_string()));
            }
            o.values().for_each(|x| recorrer(x, lista));
        }
        Value::Array(a) => a.iter().for_each(|x| recorrer(x, lista)),
        _ => {}
    }
}

/// Sin espacios ni controles: romperían favoritos.txt (una línea "url\ttítulo" por favorito).
fn url_valida(u: &str) -> bool {
    (u.starts_with("https://") || u.starts_with("http://")) && u.len() <= 2048 && !u.chars().any(char::is_whitespace)
}

/// Formato mozLz4 de Firefox: "mozLz40\0" + tamaño descomprimido (u32 LE) + un bloque LZ4.
fn mozlz4(datos: &[u8]) -> Option<Vec<u8>> {
    let d = datos.strip_prefix(b"mozLz40\0")?;
    let tam = u32::from_le_bytes(d.get(..4)?.try_into().ok()?) as usize;
    lz4_bloque(d.get(4..)?, tam.min(MAX_ARCHIVO as usize))
}

/// Descompresor de un bloque LZ4 (formato de bloque, sin marco). Todo acceso va con límites.
fn lz4_bloque(src: &[u8], tam: usize) -> Option<Vec<u8>> {
    let largo = |i: &mut usize, mut n: usize| -> Option<usize> {
        if n == 15 {
            loop {
                let b = *src.get(*i)?;
                *i += 1;
                n += b as usize;
                if b != 255 {
                    break;
                }
            }
        }
        Some(n)
    };
    let mut out = Vec::with_capacity(tam);
    let mut i = 0;
    while i < src.len() {
        let token = src[i];
        i += 1;
        let literales = largo(&mut i, (token >> 4) as usize)?;
        out.extend_from_slice(src.get(i..i.checked_add(literales)?)?);
        i += literales;
        if i == src.len() {
            break; // la última secuencia solo lleva literales
        }
        let distancia = u16::from_le_bytes([*src.get(i)?, *src.get(i + 1)?]) as usize;
        i += 2;
        let n = largo(&mut i, (token & 15) as usize)? + 4;
        if distancia == 0 || distancia > out.len() || out.len() + n > tam {
            return None;
        }
        let inicio = out.len() - distancia;
        for k in 0..n {
            out.push(out[inicio + k]); // byte a byte: la copia puede solaparse con lo que escribe
        }
    }
    (out.len() <= tam).then_some(out)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lz4_con_solape_y_literales_finales() {
        // "abc" + copia de 9 a distancia 3 (se solapa) + literal final "x".
        let bloque = [0x35, b'a', b'b', b'c', 3, 0, 0x10, b'x'];
        assert_eq!(lz4_bloque(&bloque, 100).unwrap(), b"abcabcabcabcx");
        let mut moz = b"mozLz40\0".to_vec();
        moz.extend_from_slice(&13u32.to_le_bytes());
        moz.extend_from_slice(&bloque);
        assert_eq!(mozlz4(&moz).unwrap(), b"abcabcabcabcx");
    }

    #[test]
    fn lz4_corrupto_no_entra_en_panico() {
        assert!(lz4_bloque(&[0x35, b'a', b'b', b'c', 9, 0], 100).is_none()); // distancia > salida
        assert!(lz4_bloque(&[0xF0, 255], 100).is_none()); // longitud cortada
        assert!(lz4_bloque(&[0x35, b'a', b'b', b'c', 3, 0], 5).is_none()); // excede el tamaño
    }

    #[test]
    fn aplana_chromium_y_firefox() {
        let chromium = serde_json::json!({"roots": {"bookmark_bar": {"children": [
            {"type": "url", "name": "Rust", "url": "https://rust-lang.org/"},
            {"type": "folder", "name": "F", "children": [{"type": "url", "name": "", "url": "http://a.mx/"}]},
            {"type": "url", "name": "js", "url": "javascript:alert(1)"}]}}});
        let firefox = serde_json::json!({"children": [{"children": [
            {"type": "text/x-moz-place", "title": "MDN", "uri": "https://developer.mozilla.org/"},
            {"type": "text/x-moz-place", "title": "q", "uri": "place:sort=8"}]}]});
        let (mut a, mut b) = (Vec::new(), Vec::new());
        recorrer(&chromium, &mut a);
        recorrer(&firefox, &mut b);
        assert_eq!(a, [("Rust".into(), "https://rust-lang.org/".into()), (String::new(), "http://a.mx/".into())]);
        assert_eq!(b, [("MDN".to_string(), "https://developer.mozilla.org/".to_string())]);
    }
}

#[cfg(test)]
mod prueba_real {
    #[test]
    #[ignore] // lee los navegadores de este equipo: `cargo test -- --ignored --nocapture`
    fn navegadores_de_este_equipo() {
        for [id, nombre] in super::disponibles() {
            println!("{nombre}: {:?} marcadores", super::marcadores(id).map(|l| l.len()));
        }
    }
}
