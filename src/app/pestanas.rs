//! Abrir, crear, activar y cerrar pestañas.

use crate::app::{Evento, Fabrica, Pestana};
use crate::app::ventana::rects;
use crate::nav::{INICIO, pagina_nav};
use crate::plataforma::{con_extensiones, con_opener, con_perfil, construir, nativo};
use crate::scripts::{CAMBIO_URL_JS, DEVTOOLS, atajos_js, modo_dark_js};
use crate::urls::{abrir_tras_descarga, descarga_permitida, url_visible};
use super::App;
use std::time::Instant;
use wry::{WebView, WebViewBuilder};

/// Tras cerrar `cerrada`, a qué índice pasa la activa (quedan `restantes` > 0).
pub fn indice_tras_cerrar(activa: usize, cerrada: usize, restantes: usize) -> usize {
    if cerrada < activa { activa - 1 } else { activa.min(restantes - 1) }
}

pub fn titulo_ventana(titulo: &str) -> &str {
    if titulo.is_empty() { "Brandino" } else { titulo }
}

impl App {
    pub fn abrir(&mut self, url: &str) -> wry::Result<()> {
        let id = self.fabrica.nuevo_id();
        let webview = self.crear_webview(id, url)?;
        self.adoptar(id, url.to_string(), webview);
        Ok(())
    }

    /// Pone un WebView ya creado en una pestaña nueva y la activa.
    pub fn adoptar(&mut self, id: u32, url: String, webview: WebView) {
        self.pestanas.push(Pestana { id, titulo: String::new(), url, ultimo_uso: Instant::now(), webview: Some(webview) });
        self.activar(self.pestanas.len() - 1);
    }

    /// Se usa al abrir y al despertar: el id se conserva, así los eventos siguen llegando a su pestaña.
    pub fn crear_webview(&mut self, id: u32, url: &str) -> wry::Result<WebView> {
        // WebKitGTK registra el protocolo en el contexto compartido: solo la primera vez.
        let registrar_nav = !cfg!(target_os = "linux") || !self.contexto.is_custom_protocol_registered("nav");
        let builder = WebViewBuilder::new_with_web_context(&mut self.contexto)
            .with_url(url)
            .with_initialization_script(&modo_dark_js(self.ajustes.modo_dark));
        crear_webview(&self.fabrica, id, builder, registrar_nav)
    }
}

/// Ventana emergente (window.open, target=_blank): una pestaña nuestra, nunca una ventana del motor sin
/// barra de dirección (phishing). Se crea enlazada a su página (window.opener) para que los inicios de
/// sesión en ventana ("Entrar con Google/Microsoft") puedan avisarle al terminar.
fn emergente(f: &Fabrica, id: u32, url: String, opener: wry::NewWindowOpener) -> wry::NewWindowResponse {
    // Solo de la pestaña activa, con límite, y http(s) o about:blank (muchos logins abren en blanco y luego navegan).
    let esquema = url.starts_with("https://") || url.starts_with("http://") || url == "about:blank";
    if f.activa.get() != id || !esquema || !f.cupo_pagina() {
        return wry::NewWindowResponse::Deny;
    }
    let nueva = f.nuevo_id();
    // Sin URL: la carga el motor. El modo dark se aplica al empezar a cargar (Evento::Url).
    let builder = con_opener(WebViewBuilder::new(), opener)
        // Al terminar, el login llama a window.close(): que cierre la pestaña y no deje la vista destruida.
        .with_initialization_script("window.close = () => window.ipc.postMessage('cerrar');");
    // En Linux "nav" ya está en el contexto compartido con la página que la abre.
    match crear_webview(f, nueva, builder, !cfg!(target_os = "linux")) {
        Ok(w) => {
            let respuesta = nativo(&w);
            f.nuevas.borrow_mut().push((nueva, url, w));
            let _ = f.proxy.send_event(Evento::Emergente);
            respuesta
        }
        Err(e) => {
            eprintln!("no se pudo abrir la ventana emergente: {e}");
            wry::NewWindowResponse::Deny
        }
    }
}

/// Configuración común de toda pestaña: atajos, permisos, descargas, IPC y emergentes.
fn crear_webview(f: &Fabrica, id: u32, builder: WebViewBuilder<'_>, registrar_nav: bool) -> wry::Result<WebView> {
    let (p0, p1, p2, p4, f3) = (f.proxy.clone(), f.proxy.clone(), f.proxy.clone(), f.proxy.clone(), f.clone());
    let mut builder = con_extensiones(con_perfil(builder), None)
        .with_bounds(rects(&f.window).1)
        .with_devtools(DEVTOOLS)
        .with_initialization_script(atajos_js())
        .with_initialization_script(CAMBIO_URL_JS)
        .with_initialization_script(crate::claves::DETECTAR_JS)
        .with_new_window_req_handler(move |url, features| emergente(&f3, id, url, features.opener))
        // Cámara, micrófono, ubicación, notificaciones, portapapeles…: denegado sin preguntar.
        // Autoplay queda al motor: denegarlo solo impide que un vídeo arranque solo.
        .with_permission_handler(|tipo| match tipo {
            wry::PermissionKind::Autoplay => wry::PermissionResponse::Default,
            _ => wry::PermissionResponse::Deny,
        })
        .with_download_started_handler(|origen, destino| descarga_permitida(&origen, destino))
        // Solo Windows: macOS no da la ruta descargada y WebKitGTK no trae visor de PDF.
        .with_download_completed_handler(move |_, ruta, ok| {
            if let Some(url) = abrir_tras_descarga(ruta.as_deref(), ok && cfg!(target_os = "windows")) {
                let _ = p4.send_event(Evento::PdfDescargado(url));
            }
        })
        .with_ipc_handler(move |req| {
            // El motor pone en uri la URL del documento que envía: una web ajena no puede falsearla.
            let propia = req.uri().to_string().starts_with(INICIO);
            let _ = p0.send_event(Evento::Pagina(id, req.into_body(), propia));
        })
        .with_on_page_load_handler(move |_, url| {
            let _ = p1.send_event(Evento::Url(id, url));
        })
        .with_document_title_changed_handler(move |t| {
            let _ = p2.send_event(Evento::Titulo(id, t));
        });
    if registrar_nav {
        builder = builder.with_custom_protocol("nav".into(), |_, req| pagina_nav(req.uri().path()));
    }
    let webview = construir(
        builder,
        &f.window,
        #[cfg(target_os = "linux")]
        &f.contenedor,
    )?;
    #[cfg(not(target_os = "windows"))]
    if let Some(filtro) = f.filtro.borrow().as_ref() {
        crate::filtros::aplicar(&webview, filtro);
    }
    Ok(webview)
}

impl App {
    pub fn activar(&mut self, i: usize) {
        let ahora = Instant::now();
        // La que deja de ser activa empieza a contar inactividad desde ahora.
        if let Some(anterior) = self.pestanas.get_mut(self.activa) {
            anterior.ultimo_uso = ahora;
        }
        self.activa = i;
        self.pestanas[i].ultimo_uso = ahora;
        self.fabrica.activa.set(self.pestanas[i].id); // para las emergentes, que llegan fuera de App

        // Despertar: se recrea el WebView desde la URL guardada.
        if self.pestanas[i].webview.is_none() {
            let (id, url) = (self.pestanas[i].id, self.pestanas[i].url.clone());
            match self.crear_webview(id, &url) {
                Ok(w) => self.pestanas[i].webview = Some(w),
                Err(e) => eprintln!("no se pudo despertar la pestaña {id}: {e}"),
            }
        }

        self.colocar();
        let p = &self.pestanas[i];
        if let Some(w) = &p.webview {
            let _ = w.focus();
        }
        self.fabrica.window.set_title(titulo_ventana(&p.titulo));
        let _ = self.barra.evaluate_script(&format!("ponerUrl({:?}, true)", url_visible(&p.url)));
        self.pintar();
    }

    /// Quitar la pestaña del Vec hace drop del WebView, y wry lo destruye.
    pub fn cerrar(&mut self, i: usize) -> bool {
        self.pestanas.remove(i);
        if self.pestanas.is_empty() {
            return false;
        }
        // Se fija antes de activar: el índice viejo puede apuntar a otra pestaña o fuera del Vec.
        self.activa = indice_tras_cerrar(self.activa, i, self.pestanas.len());
        self.activar(self.activa);
        true
    }

    pub fn indice(&self, id: u32) -> Option<usize> {
        self.pestanas.iter().position(|p| p.id == id)
    }

    /// "tab:3" con prefijo "tab:" -> índice de la pestaña con id 3, si existe.
    pub fn indice_de(&self, msg: &str, prefijo: &str) -> Option<usize> {
        self.indice(msg.strip_prefix(prefijo)?.parse().ok()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activa_tras_cerrar() {
        // [A, B*, C] cierro A -> [B*, C]: activa pasa de 1 a 0
        assert_eq!(indice_tras_cerrar(1, 0, 2), 0);
        // [A, B*, C] cierro B (activa) -> [A, C*]: queda la de la derecha
        assert_eq!(indice_tras_cerrar(1, 1, 2), 1);
        // [A, B, C*] cierro C (activa, última) -> [A, B*]
        assert_eq!(indice_tras_cerrar(2, 2, 2), 1);
        // [A*, B, C] cierro C -> activa sigue en 0
        assert_eq!(indice_tras_cerrar(0, 2, 2), 0);
    }
}
