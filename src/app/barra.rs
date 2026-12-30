//! Barra superior: inicio, favoritos y repintado de pestañas.

use crate::ajustes::cargar_idiomas;
use crate::almacen::{MAX_AVATAR, cargar_imagen, guardar};
use crate::app::ventana::SIN_MARCO;
use crate::favoritos::{MAX_FAVORITOS, limpiar_titulo};
use crate::perfil::{incognito, perfil};
use super::App;
use serde_json::json;

pub const BARRA_HTML: &str = include_str!("../barra.html");

pub const I18N_JS: &str = include_str!("../i18n.js");

impl App {
    /// La estrella: añade la página activa a favoritos, o la quita si ya estaba.
    pub fn alternar_favorito(&mut self) {
        let p = &self.pestanas[self.activa];
        if !(p.url.starts_with("https://") || p.url.starts_with("http://")) {
            return;
        }
        if self.favoritos.iter().any(|(_, u)| *u == p.url) {
            let url = p.url.clone();
            self.favoritos.retain(|(_, u)| *u != url);
        } else if self.favoritos.len() < MAX_FAVORITOS {
            self.favoritos.push((limpiar_titulo(&p.titulo), p.url.clone()));
        }
        self.guardar_favoritos();
    }

    pub fn guardar_favoritos(&self) {
        let texto: Vec<String> = self.favoritos.iter().map(|(t, u)| format!("{u}\t{t}")).collect();
        if let Err(e) = guardar("favoritos.txt", &texto.join("\n")) {
            eprintln!("no se pudieron guardar los favoritos: {e}");
        }
        self.pintar_favoritos();
    }

    /// Idioma, perfil, buscador y favoritos de la barra. Se repite al cambiar los ajustes.
    pub fn iniciar_barra(&self) {
        let b = &self.ajustes.buscadores[self.ajustes.buscador];
        let cfg = json!({
            "idiomas": cargar_idiomas().0,
            "idioma": self.ajustes.idioma,
            "perfil": perfil(),
            "incognito": incognito(),
            "oscuro": self.ajustes.oscuro || incognito(),
            "avatar": cargar_imagen("avatar.txt", MAX_AVATAR),
            "maximizada": self.fabrica.window.is_maximized(),
            "sin_marco": SIN_MARCO,
            "sugerencias":self.ajustes.sugerencias && !b.sugerir.is_empty(),
            "buscador": b.nombre,
        });
        let _ = self.barra.evaluate_script(&format!("iniciar({cfg})"));
        self.pintar_favoritos();
    }

    pub fn pintar_favoritos(&self) {
        let lista: Vec<[&String; 2]> = self.favoritos.iter().map(|(t, u)| [t, u]).collect();
        let _ = self.barra.evaluate_script(&format!("favoritos({})", json!(lista)));
    }

    pub fn enfocar_url(&self) {
        let _ = self.barra.focus();
        let _ = self.barra.evaluate_script("u.focus()");
    }

    pub fn pintar(&self) {
        // {:?} produce literales de string con escapes válidos en JS: un título no puede inyectar código.
        let lista: Vec<String> = self
            .pestanas
            .iter()
            .map(|p| format!("[{},{:?},{}]", p.id, p.titulo, p.webview.is_none()))
            .collect();
        let activa = self.pestanas[self.activa].id;
        let _ = self.barra.evaluate_script(&format!("pintar([{}], {activa})", lista.join(",")));
    }
}
