//! Historial de URLs y contador de visitas por sitio.

use crate::almacen::guardar;
use crate::nav::INICIO;
use crate::perfil::{incognito, ruta_datos};
use crate::urls::origen;

pub const MAX_SITIOS: usize = 8; // accesos de la página de inicio: los 8 sitios más visitados

pub const MAX_VISITAS: usize = 300; // sitios con contador de visitas; los menos visitados se olvidan

pub const MAX_HISTORIAL: usize = 1000; // URLs únicas guardadas para autocompletar

/// Pone `url` al frente sin duplicados. Devuelve false si no hay nada que guardar
/// (no es http/https, o ya era la más reciente: cada navegación avisa al empezar y al terminar).
pub fn registrar(historial: &mut Vec<String>, url: &str) -> bool {
    if !(url.starts_with("https://") || url.starts_with("http://"))
        || url.starts_with(INICIO)
        || historial.first().is_some_and(|u| u == url)
    {
        return false;
    }
    historial.retain(|u| u != url);
    historial.insert(0, url.to_string());
    historial.truncate(MAX_HISTORIAL);
    true
}

/// Suma una visita al sitio de `url`. Más visitados primero; con empate, el que llegó antes.
/// Con MAX_VISITAS sitios, uno nuevo sustituye al menos visitado.
pub fn contar_visita(visitas: &mut Vec<(String, u32)>, url: &str) -> bool {
    let Some(o) = origen(url) else { return false };
    match visitas.iter_mut().find(|(s, _)| *s == o) {
        Some((_, n)) => *n = n.saturating_add(1),
        None => {
            if visitas.len() >= MAX_VISITAS {
                visitas.pop();
            }
            visitas.push((o, 1));
        }
    }
    visitas.sort_by(|a, b| b.1.cmp(&a.1));
    true
}

/// Una línea por sitio: "visitas<TAB>origen". Sin archivo (versión anterior) se parte del historial.
pub fn cargar_visitas() -> Vec<(String, u32)> {
    if incognito() {
        return Vec::new();
    }
    match ruta_datos("visitas.txt").and_then(|r| std::fs::read_to_string(r).ok()) {
        Some(t) => leer_visitas(&t),
        None => {
            let mut v = Vec::new();
            for url in cargar_historial().iter().rev() {
                contar_visita(&mut v, url);
            }
            v
        }
    }
}

pub fn leer_visitas(texto: &str) -> Vec<(String, u32)> {
    let mut v: Vec<(String, u32)> = texto
        .lines()
        .filter_map(|l| {
            let (n, s) = l.split_once('\t')?;
            Some((origen(s).filter(|o| o == s)?, n.parse().ok()?))
        })
        .take(MAX_VISITAS)
        .collect();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    v
}

pub fn guardar_visitas(visitas: &[(String, u32)]) -> std::io::Result<()> {
    let lineas: Vec<String> = visitas.iter().map(|(s, n)| format!("{n}\t{s}")).collect();
    guardar("visitas.txt", &lineas.join("\n"))
}

/// Los MAX_SITIOS sitios más visitados, para la página de inicio.
pub fn sitios_mas_usados(visitas: &[(String, u32)]) -> Vec<String> {
    visitas.iter().take(MAX_SITIOS).map(|(s, _)| s.clone()).collect()
}

/// Una URL por línea. Si el archivo no existe (primer arranque) el historial empieza vacío.
pub fn cargar_historial() -> Vec<String> {
    if incognito() {
        return Vec::new();
    }
    let Some(texto) = ruta_datos("historial.txt").and_then(|r| std::fs::read_to_string(r).ok()) else {
        return Vec::new();
    };
    texto.lines().filter(|l| !l.is_empty()).take(MAX_HISTORIAL).map(String::from).collect()
}

pub fn guardar_historial(historial: &[String]) -> std::io::Result<()> {
    guardar("historial.txt", &historial.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nav::INICIO;
    

    #[test]
    fn sitios_mas_visitados() {
        let mut v = Vec::new();
        for url in ["https://example.com/", "https://www.youtube.com/watch?v=1", "https://www.youtube.com/", "http://x.org?a=1", "https://www.youtube.com/x"] {
            assert!(contar_visita(&mut v, url));
        }
        assert!(!contar_visita(&mut v, "file:///C:/x.txt"));
        assert!(!contar_visita(&mut v, INICIO.replace("http://", "about:").as_str()));
        // YouTube 3 visitas primero; empate a 1: el que llegó antes.
        assert_eq!(sitios_mas_usados(&v), ["https://www.youtube.com/", "https://example.com/", "http://x.org/"]);
        for n in 0..20 {
            contar_visita(&mut v, &format!("https://s{n}.com/"));
        }
        assert_eq!(sitios_mas_usados(&v).len(), MAX_SITIOS);
        assert_eq!(sitios_mas_usados(&v)[0], "https://www.youtube.com/"); // los nuevos no desplazan al más usado
        // Ida y vuelta por el archivo; líneas basura o con origen alterado se descartan.
        let texto: Vec<String> = v.iter().map(|(s, n)| format!("{n}\t{s}")).collect();
        assert_eq!(leer_visitas(&texto.join("\n")), v);
        assert!(leer_visitas("x\thttps://a.com/\n3\thttps://a.com/ruta\n2\tjavascript:alert(1)").is_empty());
    }

    #[test]
    fn historial_sin_duplicados() {
        let mut h = Vec::new();
        assert!(registrar(&mut h, "https://a.com"));
        assert!(!registrar(&mut h, "https://a.com")); // inicio + fin de la misma carga: una sola escritura
        assert!(registrar(&mut h, "https://b.com"));
        assert!(registrar(&mut h, "https://a.com")); // revisitar la sube al frente, sin duplicar
        assert_eq!(h, ["https://a.com", "https://b.com"]);
        assert!(!registrar(&mut h, "about:blank"));
        assert!(!registrar(&mut h, "file:///C:/secreto.txt"));
        assert!(!registrar(&mut h, INICIO));
        for n in 0..MAX_HISTORIAL + 10 {
            registrar(&mut h, &format!("https://x{n}.com"));
        }
        assert_eq!(h.len(), MAX_HISTORIAL);
    }
}
