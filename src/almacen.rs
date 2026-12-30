//! Escritura de archivos del perfil e imágenes (fondo, avatar).

use crate::perfil::{incognito, ruta_datos};

pub const MAX_FONDO: usize = 8 * 1024 * 1024; // data URL JPEG ya reescalado: suele rondar 0.5–1.5 MB

pub const MAX_AVATAR: usize = 256 * 1024; // foto de perfil: JPEG 128x128 en data URL

/// Escribe a un temporal y renombra: un cierre a medias no deja el archivo truncado.
pub fn guardar(archivo: &str, contenido: &str) -> std::io::Result<()> {
    if incognito() {
        return Ok(()); // incógnito no deja rastro: ni historial, ni visitas, ni cambios de ajustes
    }
    let ruta = ruta_datos(archivo).ok_or_else(|| std::io::Error::other("sin carpeta de datos"))?;
    std::fs::create_dir_all(ruta.parent().unwrap())?;
    let tmp = ruta.with_extension("tmp");
    std::fs::write(&tmp, contenido)?;
    std::fs::rename(tmp, ruta)
}

/// Solo un JPEG en base64 de como mucho `max` bytes: el valor se incrusta tal cual en CSS o en un <img>.
pub fn jpeg_valido(dato: &str, max: usize) -> bool {
    dato.len() <= max
        && dato
            .strip_prefix("data:image/jpeg;base64,")
            .is_some_and(|b| !b.is_empty() && b.bytes().all(|c| c.is_ascii_alphanumeric() || b"+/=".contains(&c)))
}

pub fn fondo_valido(dato: &str) -> bool {
    jpeg_valido(dato, MAX_FONDO)
}

/// Fondo (fondo.txt) o foto de perfil (avatar.txt). Vacío = quitarla.
pub fn guardar_imagen(archivo: &str, dato: &str, max: usize) -> std::io::Result<()> {
    if incognito() {
        return Ok(());
    }
    if dato.is_empty() {
        return match ruta_datos(archivo).map(std::fs::remove_file) {
            Some(Err(e)) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    if !jpeg_valido(dato, max) {
        return Err(std::io::Error::other("imagen no válida"));
    }
    guardar(archivo, dato)
}

pub fn cargar_imagen(archivo: &str, max: usize) -> String {
    ruta_datos(archivo)
        .and_then(|r| std::fs::read_to_string(r).ok())
        .filter(|d| jpeg_valido(d, max))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fondo_solo_jpeg_base64() {
        assert!(fondo_valido("data:image/jpeg;base64,/9j/4AAQSkZJRg=="));
        assert!(!fondo_valido("data:image/jpeg;base64,"));
        assert!(!fondo_valido("data:image/png;base64,iVBOR"));
        assert!(!fondo_valido(r#"data:image/jpeg;base64,AA")}body{x:url("evil"#)); // inyección CSS
        assert!(!fondo_valido(&format!("data:image/jpeg;base64,{}", "A".repeat(MAX_FONDO))));
    }
}
