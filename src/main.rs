//! Brandino: navegador con tao (ventana) + wry (WebView del sistema).
//!
//! Dónde va cada cosa:
//! - `app/`        estado de la ventana (`App`) partido por tema: eventos, comandos de la barra,
//!                 pestañas, hibernación, ventana, barra, páginas propias y credenciales.
//! - `perfil`      perfil activo, incógnito y rutas de datos.  `almacen`  escritura de archivos.
//! - `ajustes`, `historial`, `favoritos`: datos del usuario (cargar / validar / guardar).
//! - `nav`         páginas propias (protocolo "nav").  `scripts`  JS inyectado.
//! - `urls`        funciones puras de URLs y texto.  `plataforma`  diferencias Windows/macOS/Linux.
//! - `claves`, `extensiones`, `filtros`, `importar`: contraseñas, extensiones, bloqueo y importación.
//!
//! Regla: lógica pura en su módulo con su test; `App` solo orquesta.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")] // sin consola en release; en debug se queda para ver los eprintln

#[cfg(any(not(target_os = "windows"), test))] // en Windows bloquea la extensión; aquí solo sus tests
mod filtros;
mod extensiones;
mod claves;
mod importar;
mod ajustes;
mod almacen;
mod app;
mod favoritos;
mod historial;
mod nav;
mod perfil;
mod plataforma;
mod scripts;
mod urls;

use crate::ajustes::cargar_ajustes;
use crate::app::{App, Evento, Fabrica};
use crate::app::barra::{BARRA_HTML, I18N_JS};
use crate::app::ventana::{SIN_MARCO, rects};
use crate::favoritos::cargar_favoritos;
use crate::historial::{cargar_historial, cargar_visitas};
use crate::nav::INICIO;
use crate::perfil::{INCOGNITO, PERFIL, incognito, migrar_datos, perfil, perfil_valido, ruta_datos};
use crate::plataforma::{carpeta_extensiones, con_extensiones, con_perfil, construir};
use crate::scripts::atajos_js;
use serde_json::json;
use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use wry::{WebContext, WebViewBuilder};

fn main() -> wry::Result<()> {
    migrar_datos();
    let pedido = std::env::args().find_map(|a| a.strip_prefix("--perfil=").map(String::from));
    if let Some(p) = pedido.filter(|p| perfil_valido(p)) {
        let _ = PERFIL.set(p);
    }
    let _ = INCOGNITO.set(std::env::args().any(|a| a == "--incognito"));
    // ureq usa rustls sin proveedor por defecto: ring evita compilar aws-lc (C + CMake).
    // shortcut: ring no ofrece intercambio de claves post-cuántico (por eso el aviso de obsoleto);
    // solo lo usan las sugerencias de búsqueda. Pasar a aws-lc-rs si se usa para algo sensible.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();

    let event_loop = EventLoopBuilder::<Evento>::with_user_event().build();
    let titulo = match (incognito(), perfil()) {
        (true, _) => "Brandino — Incógnito".to_string(),
        (false, "") => "Brandino".to_string(),
        (false, p) => format!("Brandino — {p}"),
    };
    // Windows y Linux: sin marco del sistema; las pestañas hacen de barra de título, con sus propios
    // botones de minimizar/maximizar/cerrar, como Chrome. macOS conserva el marco nativo (semáforos).
    let builder = WindowBuilder::new().with_title(&titulo).with_decorations(!SIN_MARCO);
    #[cfg(target_os = "windows")]
    let builder = {
        use tao::platform::windows::WindowBuilderExtWindows;
        builder.with_undecorated_shadow(true) // sombra y bordes laterales/inferior para redimensionar
    };
    // Windows: el logo incrustado por build.rs (recurso 1) también en la barra de título y Alt+Tab.
    #[cfg(target_os = "windows")]
    let builder = {
        use tao::platform::windows::IconExtWindows;
        builder.with_window_icon(tao::window::Icon::from_resource(1, None).ok())
    };
    let window = builder.build(&event_loop).expect("no se pudo crear la ventana");

    #[cfg(target_os = "macos")]
    let _menu = plataforma::menu_macos();

    // Linux: WebKitGTK necesita un gtk::Fixed para posicionar varios WebViews.
    #[cfg(target_os = "linux")]
    let contenedor = {
        use gtk::prelude::*;
        use tao::platform::unix::WindowExtUnix;
        let fixed = gtk::Fixed::new();
        window.default_vbox().unwrap().pack_start(&fixed, true, true, 0);
        fixed.show_all();
        fixed
    };

    // El perfil predeterminado conserva la carpeta de datos de siempre; los demás usan la suya.
    let mut contexto =
        WebContext::new(if perfil().is_empty() || incognito() { None } else { ruta_datos("webview") });

    let proxy = event_loop.create_proxy();
    let barra_html = BARRA_HTML.replace("/*I18N*/", I18N_JS);
    let mut nueva_barra = |extensiones: Option<&PathBuf>| {
        let p = proxy.clone();
        construir(
            con_extensiones(
                con_perfil(WebViewBuilder::new_with_web_context(&mut contexto))
                    .with_html(barra_html.as_str())
                    .with_bounds(rects(&window).0)
                    .with_initialization_script(atajos_js())
                    .with_ipc_handler(move |req| {
                        let _ = p.send_event(Evento::Barra(req.into_body()));
                    }),
                extensiones,
            ),
            &window,
            #[cfg(target_os = "linux")]
            &contenedor,
        )
    };
    // Las extensiones se instalan en el perfil, compartido por todas las pestañas: basta cargarlas
    // una vez, con la barra. Si una carpeta rota impide crearla, se arranca sin extensiones.
    let extensiones = carpeta_extensiones();
    let barra = match nueva_barra(extensiones.as_ref()) {
        Ok(b) => b,
        Err(e) if extensiones.is_some() => {
            eprintln!("no se pudieron cargar las extensiones: {e}");
            nueva_barra(None)?
        }
        Err(e) => return Err(e),
    };

    let mut app = App {
        contexto,
        barra,
        pestanas: Vec::new(),
        activa: 0,
        historial: cargar_historial(),
        visitas: cargar_visitas(),
        favoritos: cargar_favoritos(),
        ajustes: cargar_ajustes(),
        alto_panel: 0.0,
        claves: claves::cargar(),
        clave_pendiente: None,
        verificado: None,
        fabrica: Fabrica {
            window: Rc::new(window),
            #[cfg(target_os = "linux")]
            contenedor,
            proxy,
            #[cfg(not(target_os = "windows"))]
            filtro: Default::default(),
            siguiente_id: Rc::new(Cell::new(1)),
            activa: Rc::new(Cell::new(0)),
            cupo: Rc::new(Cell::new((Instant::now(), 0))),
            nuevas: Default::default(),
        },
    };
    app.iniciar_barra();
    extensiones::aplicar_desactivadas(&app.barra);
    let _ = app.barra.evaluate_script(&format!("historial({})", json!(app.historial)));
    #[cfg(not(target_os = "windows"))]
    filtros::iniciar(app.fabrica.proxy.clone(), app.fabrica.filtro.clone());
    app.abrir(INICIO)?;

    event_loop.run(move |event, _, control_flow| {
        let seguir = match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => false,
            Event::WindowEvent { event: WindowEvent::Resized(_), .. } => {
                app.redimensionar();
                true
            }
            Event::UserEvent(ev) => app.manejar(ev), // false = se cerró la última pestaña
            _ => true,
        };
        if !seguir {
            *control_flow = ControlFlow::Exit;
            return;
        }
        app.hibernar();
        // Sin polling: solo despertamos cuando caduca la próxima pestaña inactiva.
        *control_flow = match app.proxima_hibernacion() {
            Some(t) => ControlFlow::WaitUntil(t),
            None => ControlFlow::Wait,
        };
    });
}
