//! Estado de la ventana: barra, pestañas y datos del perfil cargados.

pub mod barra;
pub mod comandos;
pub mod credenciales;
pub mod eventos;
pub mod hibernacion;
pub mod paginas;
pub mod pestanas;
pub mod ventana;

use crate::ajustes::Ajustes;
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};
use tao::event_loop::EventLoopProxy;
use tao::window::Window;
use wry::{WebContext, WebView};

pub const MAX_EMERGENTES_POR_SEG: u32 = 1; // window.open o atajos enviados en bucle no inundan de pestañas ni procesos

pub enum Evento {
    Barra(String),             // IPC de la barra (confiable)
    Pagina(u32, String, bool), // IPC de una página (no confiable: solo atajos); bool = es una página nav propia
    Url(u32, String),
    Titulo(u32, String),
    Sugerencias(String, Vec<String>), // (consulta, sugerencias del buscador)
    Extensiones(u32, Value),          // lista del gestor de extensiones para la pestaña de ajustes con ese id
    Emergente, // window.open / target=_blank: ya creada en `Fabrica::nuevas`, falta su pestaña
    PdfDescargado(String),            // URL file:/// de un PDF recién descargado: se abre en una pestaña
    ClaveVerificada(u32, String, String, bool), // (pestaña de ajustes, origen, usuario, ¿clave del equipo correcta?)
    #[cfg(not(target_os = "windows"))]
    FiltroJson(String, String), // (id, lista WebKit) convertida en segundo plano, lista para compilar
    #[cfg(not(target_os = "windows"))]
    FiltroListo, // la lista de bloqueo ya está en `App::filtro`
}

pub struct Pestana {
    pub id: u32,
    pub titulo: String,
    pub url: String,
    pub ultimo_uso: Instant,      // última vez que fue la activa
    pub webview: Option<WebView>, // None = hibernada: solo quedan url y título
}

pub struct App {
    pub contexto: WebContext, // datos del perfil (cookies, caché, sesiones), compartido por todos los WebViews
    pub barra: WebView,
    pub pestanas: Vec<Pestana>,
    pub activa: usize,
    pub historial: Vec<String>,           // más reciente primero
    pub visitas: Vec<(String, u32)>,      // sitios por número de visitas (accesos de la página de inicio)
    pub favoritos: Vec<(String, String)>, // (título, url) en orden de alta
    pub ajustes: Ajustes,
    pub alto_panel: f64, // px lógicos que el desplegable sobresale de la barra; 0 = cerrado
    pub claves: Vec<(String, String)>,                     // índice (origen, usuario); el secreto, en el sistema
    pub clave_pendiente: Option<(String, String, String)>, // login enviado esperando "¿Guardar?" en la barra
    pub verificado: Option<Instant>,                       // última clave del equipo correcta (como Chrome, vale un minuto)
    pub fabrica: Fabrica,
}

/// Lo necesario para crear pestañas también desde el aviso de ventana emergente del motor, que llega
/// fuera de `App`: allí hay que devolver el WebView nuevo en el acto para que quede enlazado a su página.
#[derive(Clone)]
pub struct Fabrica {
    pub window: Rc<Window>,
    #[cfg(target_os = "linux")]
    pub contenedor: gtk::Fixed,
    pub proxy: EventLoopProxy<Evento>,
    #[cfg(not(target_os = "windows"))]
    pub filtro: crate::filtros::Ranura, // bloqueo de anuncios de WebKit (en Windows lo hace la extensión)
    pub siguiente_id: Rc<Cell<u32>>,
    pub activa: Rc<Cell<u32>>, // id de la pestaña activa
    pub cupo: Rc<Cell<(Instant, u32)>>, // (inicio del segundo actual, acciones de páginas pedidas en él)
    pub nuevas: Rc<RefCell<Vec<(u32, String, WebView)>>>, // emergentes creadas, esperando su `Pestana`
}

impl Fabrica {
    pub fn nuevo_id(&self) -> u32 {
        let id = self.siguiente_id.get();
        self.siguiente_id.set(id + 1);
        id
    }

    /// Acciones que una página puede pedir (emergentes y atajos): como mucho MAX_EMERGENTES_POR_SEG por segundo.
    pub fn cupo_pagina(&self) -> bool {
        let ahora = Instant::now();
        let (inicio, n) = self.cupo.get();
        let (inicio, n) = if ahora.duration_since(inicio) >= Duration::from_secs(1) { (ahora, 1) } else { (inicio, n + 1) };
        self.cupo.set((inicio, n));
        n <= MAX_EMERGENTES_POR_SEG
    }
}
