//! Favoritos guardados del perfil.

use crate::perfil::ruta_datos;

pub const MAX_FAVORITOS: usize = 500;

/// Una línea por favorito: "url<TAB>título".
pub fn cargar_favoritos() -> Vec<(String, String)> {
    let texto = ruta_datos("favoritos.txt").and_then(|r| std::fs::read_to_string(r).ok()).unwrap_or_default();
    leer_favoritos(&texto)
}

pub fn leer_favoritos(texto: &str) -> Vec<(String, String)> {
    texto
        .lines()
        .filter_map(|l| {
            let (url, titulo) = l.split_once('\t').unwrap_or((l, ""));
            (url.starts_with("https://") || url.starts_with("http://")).then(|| (titulo.to_string(), url.to_string()))
        })
        .take(MAX_FAVORITOS)
        .collect()
}

/// Sin tabuladores ni saltos (romperían el formato del archivo) y como mucho 200 caracteres.
pub fn limpiar_titulo(t: &str) -> String {
    t.chars().map(|c| if c.is_control() { ' ' } else { c }).take(200).collect::<String>().trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::urls::leer_sugerencias;

    #[test]
    fn favoritos_y_sugerencias() {
        let f = leer_favoritos("https://a.com/\tA\njavascript:alert(1)\tmalo\nhttps://b.com/");
        assert_eq!(f, [("A".to_string(), "https://a.com/".to_string()), (String::new(), "https://b.com/".to_string())]);
        assert_eq!(limpiar_titulo(" a\tb\nc "), "a b c");
        assert_eq!(leer_sugerencias(r#"["rust",["rust lang","rustdesk"]]"#), ["rust lang", "rustdesk"]);
        assert!(leer_sugerencias("<html>").is_empty());
    }
}
