//! Tamaño y posición de la barra y las páginas en la ventana.

use super::App;
use tao::window::Window;
use wry::Rect;
use wry::dpi::{LogicalPosition, LogicalSize};

pub const ALTO_BARRA: f64 = 108.0; // 40 pestañas/título + 40 navegación + 28 favoritos (barra.html depende de este valor)

pub const SIN_MARCO: bool = !cfg!(target_os = "macos"); // barra de título propia (ver main)

/// Barra arriba con alto fijo; la página ocupa el resto.
pub fn rects(window: &Window) -> (Rect, Rect) {
    let s = window.inner_size().to_logical::<f64>(window.scale_factor());
    let barra = Rect {
        position: LogicalPosition::new(0.0, 0.0).into(),
        size: LogicalSize::new(s.width, ALTO_BARRA).into(),
    };
    let pagina = Rect {
        position: LogicalPosition::new(0.0, ALTO_BARRA).into(),
        size: LogicalSize::new(s.width, (s.height - ALTO_BARRA).max(0.0)).into(),
    };
    (barra, pagina)
}

impl App {
    pub fn redimensionar(&self) {
        let mut barra = rects(&self.fabrica.window).0;
        let s = self.fabrica.window.inner_size().to_logical::<f64>(self.fabrica.window.scale_factor());
        barra.size = LogicalSize::new(s.width, (ALTO_BARRA + self.alto_panel).min(s.height)).into();
        let _ = self.barra.set_bounds(barra);
        let _ = self.barra.evaluate_script(&format!("maximizada({})", self.fabrica.window.is_maximized()));
        self.colocar();
    }

    /// Reinsertar la barra en su contenedor la deja encima de las páginas (creadas después que ella),
    /// así el desplegable tapa solo su franja de la página, sin moverla.
    pub fn barra_al_frente(&self) {
        #[cfg(target_os = "windows")]
        {
            use tao::platform::windows::WindowExtWindows;
            use wry::WebViewExtWindows;
            let _ = self.barra.reparent(self.fabrica.window.hwnd() as isize);
        }
        #[cfg(target_os = "macos")]
        {
            use tao::platform::macos::WindowExtMacOS;
            use wry::WebViewExtMacOS;
            let _ = self.barra.reparent(self.fabrica.window.ns_window() as _);
        }
        #[cfg(target_os = "linux")]
        {
            use wry::WebViewExtUnix;
            let _ = self.barra.reparent(&self.fabrica.contenedor);
        }
    }

    /// La activa en el área de página; el resto fuera de la ventana con el mismo tamaño.
    /// No se usa set_visible(false): el motor marca la página como oculta y pausa vídeo/audio.
    pub fn colocar(&self) {
        let visible = rects(&self.fabrica.window).1;
        let mut fuera = visible;
        fuera.position = LogicalPosition::new(-100_000.0, ALTO_BARRA).into();
        for (j, p) in self.pestanas.iter().enumerate() {
            if let Some(w) = &p.webview {
                let _ = w.set_bounds(if j == self.activa { visible } else { fuera });
            }
        }
    }
}
