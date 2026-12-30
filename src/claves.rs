//! Contraseñas guardadas. El secreto nunca toca nuestros archivos: vive cifrado en el almacén del
//! sistema (Windows: Administrador de credenciales; macOS: Llavero; Linux: Secret Service) vía
//! `keyring`. Aquí solo hay un índice sin secretos (origen, usuario) para listarlas y autorrellenar.
//! Verlas en Ajustes exige la clave del equipo (Windows Hello, Touch ID/contraseña del Mac, polkit).

pub const MAX: usize = 1000;
const MAX_CAMPO: usize = 512;

/// Se rellena en el marco principal desde Rust: (usuario, contraseña) solo para su propio origen.
pub const RELLENAR_JS: &str = r#"(([usuario, clave]) => {
  const p = [...document.querySelectorAll('input[type=password]')].find(i => i.offsetParent !== null);
  if (!p || p.value) return;
  const u = [...(p.form || document).querySelectorAll('input[type=text], input[type=email], input:not([type])')]
    .filter(i => i.offsetParent !== null && (i.compareDocumentPosition(p) & Node.DOCUMENT_POSITION_FOLLOWING)).pop();
  // Setter nativo + evento input: así React y compañía ven el valor.
  const poner = (el, v) => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, v);
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  };
  if (u && usuario && !u.value) poner(u, usuario);
  poner(p, clave);
})"#;

/// Se inyecta en cada página: avisa al enviar un login y pide relleno cuando aparece un campo de contraseña.
pub const DETECTAR_JS: &str = r#"(() => {
  const visible = () => [...document.querySelectorAll('input[type=password]')].find(i => i.offsetParent !== null);
  const enviar = () => {
    const p = visible();
    if (!p || !p.value) return;
    const u = [...(p.form || document).querySelectorAll('input[type=text], input[type=email], input:not([type])')]
      .filter(i => i.compareDocumentPosition(p) & Node.DOCUMENT_POSITION_FOLLOWING).pop();
    window.ipc.postMessage('clave-guardar:' + JSON.stringify([u ? u.value : '', p.value]));
  };
  addEventListener('submit', enviar, true);
  addEventListener('click', e => { if (e.target.closest?.('button, input[type=submit]')) enviar(); }, true);
  addEventListener('keydown', e => { if (e.key === 'Enter' && e.target.type === 'password') enviar(); }, true);
  let pedido = false;
  const pedir = () => { if (!pedido && visible()) { pedido = true; window.ipc.postMessage('clave-pedir'); } };
  addEventListener('DOMContentLoaded', pedir);
  addEventListener('load', pedir);
  addEventListener('focusin', e => { if (e.target.type === 'password') pedir(); }, true);
})();"#;

/// Solo https (o http a este mismo equipo): por http en claro no se guarda ni se rellena nada.
pub fn origen(url: &str) -> Option<String> {
    let o = crate::urls::origen(url)?;
    // Host exacto (con o sin puerto): "http://localhost.evil.com" no es este equipo.
    let host = o.strip_prefix("http://").map(|h| h.trim_end_matches('/').split(':').next().unwrap_or(""));
    let local = matches!(host, Some("localhost" | "127.0.0.1"));
    (o.starts_with("https://") || local).then_some(o)
}

/// Datos que manda una página (no confiable): longitud acotada y usuario sin tabuladores ni saltos.
pub fn valido(usuario: &str, clave: &str) -> bool {
    !clave.is_empty() && clave.len() <= MAX_CAMPO && usuario.len() <= MAX_CAMPO && !usuario.chars().any(char::is_control)
}

fn entrada(origen: &str, usuario: &str) -> keyring::Result<keyring::Entry> {
    keyring::Entry::new(&format!("brandino:{}", crate::perfil::perfil()), &format!("{origen} {usuario}"))
}

pub fn guardar(origen: &str, usuario: &str, clave: &str) -> keyring::Result<()> {
    entrada(origen, usuario)?.set_password(clave)
}

pub fn leer(origen: &str, usuario: &str) -> Option<String> {
    entrada(origen, usuario).and_then(|e| e.get_password()).ok()
}

pub fn borrar(origen: &str, usuario: &str) {
    if let Err(e) = entrada(origen, usuario).and_then(|e| e.delete_credential()) {
        eprintln!("no se pudo borrar la contraseña: {e}");
    }
}

/// Índice (origen, usuario), más reciente primero. Una línea "origen\tusuario" por contraseña.
pub fn cargar() -> Vec<(String, String)> {
    let texto = crate::perfil::ruta_datos("claves.txt").and_then(|r| std::fs::read_to_string(r).ok()).unwrap_or_default();
    texto
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(o, u)| (o.to_string(), u.to_string()))
        .take(MAX)
        .collect()
}

pub fn guardar_indice(lista: &[(String, String)]) {
    let texto: Vec<String> = lista.iter().map(|(o, u)| format!("{o}\t{u}")).collect();
    if let Err(e) = crate::almacen::guardar("claves.txt", &texto.join("\n")) {
        eprintln!("no se pudo guardar el índice de contraseñas: {e}");
    }
}

/// Pide la clave del equipo con el diálogo del sistema; `listo(true)` solo si el usuario se verificó.
#[cfg(target_os = "windows")]
pub fn verificar(window: &tao::window::Window, motivo: &str, listo: impl FnOnce(bool) + Send + 'static) {
    use tao::platform::windows::WindowExtWindows;
    use windows::Security::Credentials::UI::{UserConsentVerificationResult, UserConsentVerifier};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::WinRT::{IUserConsentVerifierInterop, RO_INIT_MULTITHREADED, RoInitialize};
    use windows::core::HSTRING;
    // shortcut: Windows Hello (PIN, huella o rostro) obligatorio; sin Hello configurado se deniega.
    // Si hiciera falta, alternativa con contraseña: CredUIPromptForWindowsCredentialsW + LogonUserW.
    let (hwnd, motivo) = (window.hwnd() as isize, HSTRING::from(motivo));
    std::thread::spawn(move || {
        let ok = (|| -> windows::core::Result<bool> {
            unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
            let interop = windows::core::factory::<UserConsentVerifier, IUserConsentVerifierInterop>()?;
            let op: windows_future::IAsyncOperation<UserConsentVerificationResult> =
                unsafe { interop.RequestVerificationForWindowAsync(HWND(hwnd as _), &motivo)? };
            Ok(op.join()? == UserConsentVerificationResult::Verified)
        })();
        listo(ok.unwrap_or_else(|e| {
            eprintln!("verificación de Windows Hello: {e}");
            false
        }));
    });
}

#[cfg(target_os = "macos")]
pub fn verificar(_window: &tao::window::Window, motivo: &str, listo: impl FnOnce(bool) + Send + 'static) {
    use objc2_foundation::{NSError, NSString};
    use objc2_local_authentication::{LAContext, LAPolicy};
    // Touch ID o, si no hay, la contraseña del Mac. El bloque retiene el contexto hasta la respuesta.
    let contexto = unsafe { LAContext::new() };
    let retenido = contexto.clone();
    let listo = std::sync::Mutex::new(Some(listo));
    let respuesta = block2::RcBlock::new(move |ok: objc2::runtime::Bool, _: *mut NSError| {
        let _ = &retenido;
        if let Some(f) = listo.lock().ok().and_then(|mut l| l.take()) {
            f(ok.as_bool());
        }
    });
    unsafe {
        contexto.evaluatePolicy_localizedReason_reply(
            LAPolicy::DeviceOwnerAuthentication,
            &NSString::from_str(motivo),
            &respuesta,
        )
    };
}

#[cfg(target_os = "linux")]
pub fn verificar(_window: &tao::window::Window, _motivo: &str, listo: impl FnOnce(bool) + Send + 'static) {
    // polkit muestra el diálogo de contraseña del escritorio; pkexec sale con 0 solo si se autenticó.
    // shortcut: la acción de pkexec pide credenciales de administrador (en un escritorio normal, las
    // del propio usuario); con un usuario sin sudo haría falta una acción polkit propia.
    std::thread::spawn(move || {
        listo(std::process::Command::new("pkexec").arg("true").status().is_ok_and(|s| s.success()))
    });
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn solo_https_o_local() {
        assert_eq!(origen("https://banco.mx/login?x=1").as_deref(), Some("https://banco.mx/"));
        assert_eq!(origen("http://banco.mx/login"), None);
        assert_eq!(origen("http://localhost:8080/").as_deref(), Some("http://localhost:8080/"));
        assert_eq!(origen("nav://localhost/ajustes"), None);
        assert_eq!(origen("http://localhost.evil.com/login"), None);
        assert_eq!(origen("http://127.0.0.1.nip.io/"), None);
        assert_eq!(origen("http://127.0.0.1/").as_deref(), Some("http://127.0.0.1/"));
    }

    #[test]
    fn datos_de_pagina_acotados() {
        assert!(valido("ana@x.mx", "secreta"));
        assert!(valido("", "secreta"));
        assert!(!valido("ana", ""));
        assert!(!valido("ana\tx", "secreta"));
        assert!(!valido("ana", &"x".repeat(MAX_CAMPO + 1)));
    }
}

#[cfg(test)]
mod prueba_real {
    #[test]
    #[ignore] // escribe en el almacén del sistema: `cargo test -- --ignored`
    fn ida_y_vuelta_en_el_almacen_del_sistema() {
        let (o, u) = ("https://prueba.brandino.invalid/", "yo@prueba");
        super::guardar(o, u, "s3cret0").unwrap();
        assert_eq!(super::leer(o, u).as_deref(), Some("s3cret0"));
        super::borrar(o, u);
        assert_eq!(super::leer(o, u), None);
    }
}
