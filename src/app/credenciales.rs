//! Guardar y rellenar contraseñas desde las páginas.

use crate::nav::INICIO;
use crate::perfil::incognito;
use super::App;
use serde_json::json;
use wry::WebView;

impl App {
    /// Solo nuestra página de ajustes (también ajustes#perfil…): datos privados nunca van a páginas ajenas.
    pub fn pagina_ajustes(&self, id: u32) -> Option<&WebView> {
        let ajustes = format!("{INICIO}ajustes");
        let p = self.indice(id).map(|i| &self.pestanas[i]).filter(|p| p.url.starts_with(&ajustes))?;
        p.webview.as_ref().filter(|w| w.url().is_ok_and(|u| u.starts_with(&ajustes)))
    }

    /// Página ajena (no confiable): el origen sale siempre de la URL real del motor, nunca del mensaje.
    pub fn clave_de_pagina(&mut self, id: u32, msg: &str) {
        let Some(i) = self.indice(id) else { return };
        let Some(w) = self.pestanas[i].webview.as_ref() else { return };
        let Some(origen) = w.url().ok().as_deref().and_then(crate::claves::origen) else { return };
        if msg == "clave-pedir" {
            let guardada = self.claves.iter().find(|(o, _)| *o == origen);
            if let Some(clave) = guardada.and_then(|(o, u)| crate::claves::leer(o, u)) {
                let datos = json!([guardada.unwrap().1, clave]);
                let _ = w.evaluate_script(&format!("({})({datos})", crate::claves::RELLENAR_JS));
            }
            return;
        }
        let Some([usuario, clave]) = msg.strip_prefix("clave-guardar:").and_then(|j| serde_json::from_str::<[String; 2]>(j).ok()) else { return };
        let ya = self.claves.iter().any(|(o, u)| *o == origen && *u == usuario);
        let pendiente = self.clave_pendiente.as_ref().is_some_and(|(o, u, c)| *o == origen && *u == usuario && *c == clave);
        if incognito() || i != self.activa || pendiente || !crate::claves::valido(&usuario, &clave)
            || (ya && crate::claves::leer(&origen, &usuario).as_deref() == Some(clave.as_str()))
            || (!ya && self.claves.len() >= crate::claves::MAX)
        {
            return;
        }
        let host = origen.split("://").nth(1).unwrap_or(&origen).trim_end_matches('/').to_string();
        let _ = self.barra.evaluate_script(&format!("preguntarClave({}, {})", json!(host), json!(usuario)));
        self.clave_pendiente = Some((origen, usuario, clave));
    }

    /// Solo entradas que están en el índice: Ajustes no puede pedir credenciales arbitrarias.
    pub fn clave_indexada(&self, json: &str) -> Option<(String, String)> {
        let [o, u] = serde_json::from_str::<[String; 2]>(json).ok()?;
        self.claves.iter().find(|(x, y)| *x == o && *y == u).cloned()
    }

    pub fn guardar_clave_pendiente(&mut self) {
        let Some((origen, usuario, clave)) = self.clave_pendiente.take() else { return };
        if let Err(e) = crate::claves::guardar(&origen, &usuario, &clave) {
            eprintln!("no se pudo guardar la contraseña en el almacén del sistema: {e}");
            return;
        }
        self.claves.retain(|(o, u)| !(*o == origen && *u == usuario));
        self.claves.insert(0, (origen, usuario));
        crate::claves::guardar_indice(&self.claves);
    }
}
