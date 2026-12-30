//! Despacho de eventos del bucle principal.

use crate::app::Evento;
use crate::app::pestanas::titulo_ventana;
use crate::historial::{MAX_HISTORIAL, contar_visita, guardar_historial, guardar_visitas, registrar};
use crate::scripts::{DEVTOOLS, modo_dark_js};
use crate::urls::{url_mismo_origen, url_visible};
use super::App;
use serde_json::json;
use std::time::Instant;

impl App {
    /// Devuelve false cuando ya no quedan pestañas.
    pub fn manejar(&mut self, ev: Evento) -> bool {
        match ev {
            Evento::Barra(msg) => return self.comando(&msg),
            #[cfg(not(target_os = "windows"))]
            Evento::FiltroJson(id, json) => crate::filtros::compilar(&id, json, self.fabrica.proxy.clone(), self.fabrica.filtro.clone()),
            #[cfg(not(target_os = "windows"))]
            Evento::FiltroListo => {
                // Las pestañas ya abiertas se filtran desde su próxima carga; las nuevas desde el inicio.
                if let Some(f) = self.fabrica.filtro.borrow().as_ref() {
                    for w in self.pestanas.iter().filter_map(|p| p.webview.as_ref()) {
                        crate::filtros::aplicar(w, f);
                    }
                }
            }
            // Frontera de confianza: una página solo puede pedir atajos, y solo si es la activa.
            // Las páginas nav propias (verificadas por el origen que reporta el motor) además
            // navegan, fijan el fondo y cambian ajustes, favoritos y perfiles.
            Evento::Pagina(id, msg, _) if msg.starts_with("url-cambio:") => {
                let dicha = &msg["url-cambio:".len()..];
                let motor = self.indice(id).and_then(|i| self.pestanas[i].webview.as_ref()).and_then(|w| w.url().ok());
                let real = motor.map(|m| if url_mismo_origen(dicha, &m) { dicha.to_string() } else { m });
                if let Some(url) = real.filter(|u| self.indice(id).is_some_and(|i| self.pestanas[i].url != *u)) {
                    return self.manejar(Evento::Url(id, url));
                }
            }
            Evento::Pagina(id, msg, _) if msg == "clave-pedir" || msg.starts_with("clave-guardar:") => {
                self.clave_de_pagina(id, &msg);
            }
            Evento::ClaveVerificada(id, origen, usuario, ok) => {
                if ok {
                    self.verificado = Some(Instant::now());
                }
                let clave = ok.then(|| crate::claves::leer(&origen, &usuario)).flatten();
                if let Some(w) = self.pagina_ajustes(id) {
                    let _ = w.evaluate_script(&format!("mostrarClave({}, {ok})", json!([origen, usuario, clave])));
                }
            }
            Evento::PdfDescargado(url) => {
                if let Err(e) = self.abrir(&url) {
                    eprintln!("no se pudo abrir el PDF descargado: {e}");
                }
            }
            Evento::Emergente => {
                let nuevas = std::mem::take(&mut *self.fabrica.nuevas.borrow_mut());
                for (id, url, webview) in nuevas {
                    self.adoptar(id, url, webview);
                }
            }
            Evento::Pagina(id, msg, propia) => {
                let activa = self.indice(id) == Some(self.activa);
                // Cualquier web puede llamar a window.ipc.postMessage sin pulsar teclas: con límite,
                // o un bucle lanzaría procesos de incógnito, pestañas o diálogos sin fin.
                let atajo = matches!(msg.as_str(), "nueva" | "cerrar" | "url" | "historial" | "incognito" | "abrir-archivo")
                    || (DEVTOOLS && msg == "devtools");
                if activa && atajo {
                    return !self.fabrica.cupo_pagina() || self.comando(&msg);
                }
                if propia {
                    if activa && msg.starts_with("ir:") {
                        return self.comando(&msg);
                    }
                    self.mensaje_propio(id, &msg);
                }
            }
            Evento::Url(id, url) => {
                if registrar(&mut self.historial, &url) {
                    if contar_visita(&mut self.visitas, &url) {
                        if let Err(e) = guardar_visitas(&self.visitas) {
                            eprintln!("no se pudieron guardar las visitas: {e}");
                        }
                    }
                    if let Err(e) = guardar_historial(&self.historial) {
                        eprintln!("no se pudo guardar el historial: {e}");
                    }
                    let _ = self.barra.evaluate_script(&format!("agregar({url:?}, {MAX_HISTORIAL})"));
                }
                if let Some(i) = self.indice(id) {
                    if i == self.activa {
                        let _ = self.barra.evaluate_script(&format!("ponerUrl({:?}, false)", url_visible(&url)));
                    }
                    // El script inicial lleva el estado de cuando se creó la pestaña: se reafirma el actual.
                    if let Some(w) = &self.pestanas[i].webview {
                        let _ = w.evaluate_script(&modo_dark_js(self.ajustes.modo_dark));
                    }
                    self.pestanas[i].url = url;
                }
            }
            Evento::Extensiones(id, lista) => {
                if let Some(w) = self.pagina_ajustes(id) {
                    let _ = w.evaluate_script(&format!("extensiones({lista})"));
                }
            }
            Evento::Titulo(id, titulo) => {
                if let Some(i) = self.indice(id) {
                    if i == self.activa {
                        self.fabrica.window.set_title(titulo_ventana(&titulo));
                    }
                    self.pestanas[i].titulo = titulo;
                    self.pintar();
                }
            }
            Evento::Sugerencias(q, lista) => {
                let _ = self.barra.evaluate_script(&format!("sugerencias({}, {})", json!(q), json!(lista)));
            }
        }
        true
    }
}
