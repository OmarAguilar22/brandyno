//! Mensajes de las páginas propias (inicio y ajustes).

use crate::ajustes::{ajustes_desde, ajustes_json};
use crate::almacen::{MAX_AVATAR, MAX_FONDO, guardar, guardar_imagen};
use crate::app::Evento;
use crate::favoritos::{MAX_FAVORITOS, limpiar_titulo};
use crate::perfil::{lanzar, listar_perfiles, perfil_valido, ruta_perfil};
use crate::scripts::modo_dark_js;
use super::App;
use serde_json::{Value, json};
use std::time::Duration;

impl App {
    /// Mensajes que solo aceptamos de nuestras páginas (inicio y ajustes).
    pub fn mensaje_propio(&mut self, id: u32, msg: &str) {
        if let Some(dato) = msg.strip_prefix("fondo:") {
            if let Err(e) = guardar_imagen("fondo.txt", dato, MAX_FONDO) {
                eprintln!("no se pudo guardar el fondo: {e}");
            }
        } else if let Some(texto) = msg.strip_prefix("ajustes:") {
            match serde_json::from_str(texto).ok().as_ref().and_then(ajustes_desde) {
                Some(a) => {
                    self.ajustes = a;
                    if let Err(e) = guardar("ajustes.json", &ajustes_json(&self.ajustes).to_string()) {
                        eprintln!("no se pudieron guardar los ajustes: {e}");
                    }
                    self.iniciar_barra(); // idioma, tema y nombre del buscador
                    for w in self.pestanas.iter().filter_map(|p| p.webview.as_ref()) {
                        let _ = w.evaluate_script(&modo_dark_js(self.ajustes.modo_dark));
                    }
                }
                None => eprintln!("ajustes rechazados: no válidos"),
            }
        } else if let Some(url) = msg.strip_prefix("fav-borrar:") {
            self.favoritos.retain(|(_, u)| u != url);
            self.guardar_favoritos();
        } else if let Some(nombre) = msg.strip_prefix("perfil-crear:") {
            let creado = perfil_valido(nombre)
                .then(|| ruta_perfil(nombre))
                .flatten()
                .map(std::fs::create_dir_all);
            if !matches!(creado, Some(Ok(()))) {
                eprintln!("no se pudo crear el perfil {nombre:?}: {creado:?}");
            }
        } else if let Some(nombre) = msg.strip_prefix("perfil-abrir:") {
            // Solo perfiles existentes: el nombre llega como argumento a un proceso nuevo.
            if listar_perfiles().iter().any(|p| p == nombre) {
                lanzar(nombre, false);
            }
        } else if let Some(dato) = msg.strip_prefix("avatar:") {
            if let Err(e) = guardar_imagen("avatar.txt", dato, MAX_AVATAR) {
                eprintln!("no se pudo guardar la foto de perfil: {e}");
            }
            self.iniciar_barra();
        } else if let Some((origen, usuario)) = msg.strip_prefix("clave-ver:").and_then(|j| self.clave_indexada(j)) {
            let proxy = self.fabrica.proxy.clone();
            let enviar = move |ok| {
                let _ = proxy.send_event(Evento::ClaveVerificada(id, origen, usuario, ok));
            };
            if self.verificado.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
                enviar(true);
            } else {
                crate::claves::verificar(&self.fabrica.window, "Brandino quiere mostrar una contraseña guardada", enviar);
            }
        } else if let Some((origen, usuario)) = msg.strip_prefix("clave-borrar:").and_then(|j| self.clave_indexada(j)) {
            crate::claves::borrar(&origen, &usuario);
            self.claves.retain(|(o, u)| !(*o == origen && *u == usuario));
            crate::claves::guardar_indice(&self.claves);
        } else if let Some(navegador) = msg.strip_prefix("importar:") {
            let antes = self.favoritos.len();
            let lista = crate::importar::marcadores(navegador);
            for (titulo, url) in lista.iter().flatten() {
                if self.favoritos.len() < MAX_FAVORITOS && !self.favoritos.iter().any(|(_, u)| u == url) {
                    self.favoritos.push((limpiar_titulo(titulo), url.clone()));
                }
            }
            self.guardar_favoritos();
            let nuevos = &self.favoritos[antes..];
            let resultado = lista.map(|_| json!({ "nuevos": nuevos, "lleno": self.favoritos.len() >= MAX_FAVORITOS }));
            if let Some(w) = self.pagina_ajustes(id) {
                let _ = w.evaluate_script(&format!("importado({})", resultado.unwrap_or(Value::Null)));
            }
        } else if msg == "extensiones" {
            self.pintar_extensiones();
        } else if let Some(resto) = msg.strip_prefix("extension:") {
            // "extension:<id>:1|0"; el id se valida antes de llegar al disco o al motor.
            if let Some((id, activa)) = resto.split_once(':').filter(|(id, _)| crate::extensiones::id_valido(id)) {
                let pagina = self.pestanas[self.activa].webview.as_ref();
                let proxy = self.fabrica.proxy.clone();
                if let Some(w) = pagina {
                    crate::extensiones::activar(w, id.to_string(), activa == "1", move || {
                        let _ = proxy.send_event(Evento::Barra("extensiones-refrescar".into()));
                    });
                }
            }
        }
    }

    /// Lista de extensiones a la página de ajustes (la activa). La respuesta del motor es asíncrona.
    pub fn pintar_extensiones(&self) {
        let Some(w) = self.pestanas[self.activa].webview.as_ref() else { return };
        let proxy = self.fabrica.proxy.clone();
        let id = self.pestanas[self.activa].id;
        crate::extensiones::listar(w, move |lista| {
            let _ = proxy.send_event(Evento::Extensiones(id, lista));
        });
    }
}
