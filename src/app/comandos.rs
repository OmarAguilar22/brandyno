//! Comandos que envía la barra (nueva pestaña, navegar, buscar…).

use crate::app::Evento;
use crate::nav::INICIO;
use crate::perfil::{lanzar, perfil};
use crate::urls::{codificar, leer_sugerencias, normalizar, ruta_a_url};
use super::App;
use std::sync::OnceLock;
use std::time::Duration;

impl App {
    pub fn comando(&mut self, msg: &str) -> bool {
        // La activa siempre está despierta salvo que falle crear su WebView.
        let pagina = self.pestanas[self.activa].webview.as_ref();
        match msg {
            "atras" => { pagina.map(|w| w.evaluate_script("history.back()")); }
            "adelante" => { pagina.map(|w| w.evaluate_script("history.forward()")); }
            "recargar" => { pagina.map(|w| w.reload()); }
            #[cfg(feature = "devtools")]
            "devtools" => { pagina.map(|w| w.open_devtools()); }
            "url" => self.enfocar_url(),
            "historial" => {
                let _ = self.barra.focus();
                let _ = self.barra.evaluate_script("abrirHistorial()");
            }
            "favorito" => self.alternar_favorito(),
            "ajustes" | "ajustes#perfil" | "ajustes#extensiones" => {
                let _ = self.abrir(&format!("{INICIO}{msg}"));
            }
            "nueva" => {
                if self.abrir(INICIO).is_ok() {
                    self.enfocar_url();
                }
            }
            "abrir-archivo" => self.abrir_archivo(),
            "cerrar" => return self.cerrar(self.activa),
            // Barra de título propia (SIN_MARCO).
            "arrastrar" => { let _ = self.fabrica.window.drag_window(); }
            "minimizar" => self.fabrica.window.set_minimized(true),
            "maximizar" => {
                self.fabrica.window.set_maximized(!self.fabrica.window.is_maximized());
            }
            "cerrar-ventana" => return false,
            "incognito" => lanzar(perfil(), true),
            "extensiones-refrescar" => self.pintar_extensiones(),
            "clave-si" => self.guardar_clave_pendiente(),
            "clave-no" => self.clave_pendiente = None,
            _ => {
                if let (Some(entrada), Some(w)) = (msg.strip_prefix("ir:"), pagina) {
                    let _ = w.load_url(&normalizar(entrada, &self.ajustes.buscadores[self.ajustes.buscador].url));
                    let _ = w.focus();
                } else if let Some(q) = msg.strip_prefix("sugerir:") {
                    self.sugerir(q);
                } else if let Some(alto) = msg.strip_prefix("panel:").and_then(|h| h.parse::<f64>().ok()) {
                    if self.alto_panel == 0.0 && alto > 0.0 {
                        self.barra_al_frente();
                    }
                    self.alto_panel = alto;
                    self.redimensionar();
                } else if let Some(i) = self.indice_de(msg, "tab:") {
                    self.activar(i);
                } else if let Some(i) = self.indice_de(msg, "cerrar:") {
                    return self.cerrar(i);
                }
            }
        }
        true
    }

    /// Ctrl+O: diálogo nativo (modal, bloquea la ventana mientras está abierto) y el archivo en una pestaña nueva.
    fn abrir_archivo(&mut self) {
        let elegido = rfd::FileDialog::new()
            .add_filter("PDF", &["pdf"])
            .add_filter("*", &["*"])
            .set_parent(&self.fabrica.window)
            .pick_file();
        if let Some(url) = elegido.as_deref().and_then(|r| r.to_str()).and_then(ruta_a_url) {
            if let Err(e) = self.abrir(&url) {
                eprintln!("no se pudo abrir el archivo: {e}");
            }
        }
    }

    /// Pide sugerencias al buscador en un hilo: la red nunca bloquea la ventana.
    pub fn sugerir(&self, q: &str) {
        let plantilla = &self.ajustes.buscadores[self.ajustes.buscador].sugerir;
        if !self.ajustes.sugerencias || plantilla.is_empty() || q.trim().is_empty() || q.len() > 200 {
            return;
        }
        let (url, q, proxy) = (plantilla.replace("%s", &codificar(q)), q.to_string(), self.fabrica.proxy.clone());
        std::thread::spawn(move || {
            static AGENTE: OnceLock<ureq::Agent> = OnceLock::new();
            let agente = AGENTE.get_or_init(|| {
                ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(3))).build().into()
            });
            let texto = agente
                .get(&url)
                .call()
                .and_then(|mut r| r.body_mut().with_config().limit(64 * 1024).read_to_string());
            match texto {
                Ok(t) => {
                    let _ = proxy.send_event(Evento::Sugerencias(q, leer_sugerencias(&t)));
                }
                Err(e) => eprintln!("sugerencias: {e}"),
            }
        });
    }
}
