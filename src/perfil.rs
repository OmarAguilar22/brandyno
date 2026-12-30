//! Perfil en uso, modo incógnito y rutas de datos en disco.

use std::path::PathBuf;
use std::sync::OnceLock;

/// Perfil en uso ("" = predeterminado). Se fija una vez al arrancar con --perfil=<nombre>.
pub static PERFIL: OnceLock<String> = OnceLock::new();

pub fn perfil() -> &'static str {
    PERFIL.get().map(String::as_str).unwrap_or("")
}

/// Ventana de incógnito (--incognito): el motor no guarda cookies ni caché (InPrivate / efímero) y
/// Brandino no escribe nada en disco ni muestra el historial. Lee ajustes y favoritos del perfil.
pub static INCOGNITO: OnceLock<bool> = OnceLock::new();

pub fn incognito() -> bool {
    *INCOGNITO.get().unwrap_or(&false)
}

/// Windows: %APPDATA%, macOS: ~/Library/Application Support, Linux: $XDG_DATA_HOME o ~/.local/share.
pub fn carpeta_base() -> Option<PathBuf> {
    let var = |k| std::env::var_os(k).map(PathBuf::from);
    #[cfg(target_os = "windows")]
    let base = var("APPDATA");
    #[cfg(target_os = "macos")]
    let base = var("HOME").map(|h| h.join("Library/Application Support"));
    #[cfg(target_os = "linux")]
    let base = var("XDG_DATA_HOME").or_else(|| var("HOME").map(|h| h.join(".local/share")));
    base
}

/// Carpeta común a todos los perfiles: <datos>/brandino.
pub fn ruta_global(archivo: &str) -> Option<PathBuf> {
    Some(carpeta_base()?.join("brandino").join(archivo))
}

/// El navegador se llamaba "navegador": se renombra su carpeta de datos una vez, para no perder
/// historial, favoritos, perfiles ni sesiones. Si ya existe "brandino" no se toca nada.
pub fn migrar_datos() {
    let Some(base) = carpeta_base() else { return };
    let (vieja, nueva) = (base.join("navegador"), base.join("brandino"));
    if vieja.is_dir() && !nueva.exists() {
        if let Err(e) = std::fs::rename(&vieja, &nueva) {
            eprintln!("no se pudo mover {} a {}: {e}", vieja.display(), nueva.display());
        }
    }
}

/// Abre otra ventana de Brandino (otro proceso) con ese perfil, o en incógnito.
pub fn lanzar(nombre: &str, incognito: bool) {
    let lanzado = std::env::current_exe().and_then(|exe| {
        let mut cmd = std::process::Command::new(exe);
        if !nombre.is_empty() {
            cmd.arg(format!("--perfil={nombre}"));
        }
        if incognito {
            cmd.arg("--incognito");
        }
        cmd.spawn()
    });
    if let Err(e) = lanzado {
        eprintln!("no se pudo abrir la ventana ({nombre:?}, incógnito: {incognito}): {e}");
    }
}

/// Carpeta de un perfil: el predeterminado usa la carpeta común (compatible con los datos de antes).
pub fn ruta_perfil(nombre: &str) -> Option<PathBuf> {
    if nombre.is_empty() { ruta_global("") } else { ruta_global("perfiles").map(|r| r.join(nombre)) }
}

/// Archivo del perfil en uso (historial, favoritos, ajustes, fondo, datos web).
pub fn ruta_datos(archivo: &str) -> Option<PathBuf> {
    Some(ruta_perfil(perfil())?.join(archivo))
}

/// El nombre acaba siendo una carpeta y un argumento de proceso: solo letras, números, espacio, - y _.
pub fn perfil_valido(nombre: &str) -> bool {
    let n = nombre.chars().count();
    (1..=32).contains(&n)
        && nombre.trim() == nombre
        && nombre.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
}

/// "" (predeterminado) + las carpetas de perfiles con nombre válido, ordenadas.
pub fn listar_perfiles() -> Vec<String> {
    let mut lista: Vec<String> = ruta_global("perfiles")
        .and_then(|r| std::fs::read_dir(r).ok())
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| perfil_valido(n))
        .collect();
    lista.sort();
    lista.insert(0, String::new());
    lista
}

/// 16 bytes estables por nombre (FNV-1a de 128 bits): el mismo perfil reabre siempre su almacén.
#[cfg(any(target_os = "macos", test))]
pub fn id_perfil(nombre: &str) -> [u8; 16] {
    let mut h: u128 = 0x6c62272e07bb014262b821756295c58d;
    for b in nombre.bytes() {
        h = (h ^ b as u128).wrapping_mul(0x0000000001000000000000000000013B);
    }
    h.to_le_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perfiles_validos() {
        assert!(perfil_valido("Trabajo"));
        assert!(perfil_valido("Casa 2_b-c"));
        assert!(perfil_valido("Ñandú"));
        for malo in ["", " x", "x ", "../x", "a/b", "a\\b", "a.b", &"x".repeat(33), "--perfil=x"] {
            assert!(!perfil_valido(malo), "{malo:?}");
        }
        assert_ne!(id_perfil("Trabajo"), id_perfil("Casa"));
        assert_eq!(id_perfil("Trabajo"), id_perfil("Trabajo"));
    }
}
