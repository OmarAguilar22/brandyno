//! JavaScript inyectado en la barra y en las páginas.

use crate::nav::INICIO;

// Cmd en macOS, Ctrl en Windows/Linux.
pub const MODIFICADOR: &str = if cfg!(target_os = "macos") { "metaKey" } else { "ctrlKey" };

// Historial: Ctrl+H en Windows/Linux; en macOS Cmd+H es "Ocultar app", así que Cmd+Y como Safari.
pub const TECLA_HISTORIAL: &str = if cfg!(target_os = "macos") { "y" } else { "h" };

// Herramientas de desarrollo: F12 o Ctrl+Shift+I; en macOS Cmd+Opt+I como Safari/Chrome.
pub const MOD_DEVTOOLS: &str = if cfg!(target_os = "macos") { "altKey" } else { "shiftKey" };

// Las versiones para usuarios no tienen DevTools: evita "pega esto en la consola" y que se lean tokens de sesión.
pub const DEVTOOLS: bool = cfg!(feature = "devtools");

/// Las SPA (YouTube, Gmail…) cambian de URL con pushState sin recargar, y el motor no avisa.
/// La página manda su location.href (el motor aún da la URL vieja justo tras pushState); Rust solo la
/// acepta si es del mismo origen que la del motor: pushState no puede salir del origen, así que no falsea nada.
pub const CAMBIO_URL_JS: &str = r#"(() => {
  const avisar = () => window.ipc.postMessage('url-cambio:' + location.href);
  // En el prototipo: cubre también History.prototype.pushState.call(history, …).
  for (const f of ['pushState', 'replaceState']) {
    const original = History.prototype[f];
    History.prototype[f] = function (...a) { const r = original.apply(this, a); avisar(); return r; };
  }
  addEventListener('popstate', avisar);
  addEventListener('hashchange', avisar);
  // Navigation API (Chromium): avisa de cualquier cambio de entrada, lo haga como lo haga la página.
  if (window.navigation) navigation.addEventListener('currententrychange', avisar);
})();"#;

/// Modo dark (como el modo "filtro" de Dark Reader): invierte la página y re-invierte fotos y vídeos
/// para que conserven su color. Se pone antes de pintar (sin destello blanco) y se quita si la página
/// ya era oscura. Las páginas propias (nav) no se tocan: siguen el tema de la interfaz.
pub fn modo_dark_js(activo: bool) -> String {
    format!(
        r#"(() => {{
  if (window !== top || location.href.startsWith({INICIO:?})) return;
  const id = 'brandino-modo-dark';
  document.getElementById(id)?.remove();
  if (!{activo}) return;
  const css = document.createElement('style');
  css.id = id;
  css.textContent = `html{{filter:invert(.93) hue-rotate(180deg)!important;background-color:#fff}}
img,video,picture,canvas,iframe,embed,object,svg image,[style*="background-image"]{{filter:invert(1) hue-rotate(180deg)!important}}`;
  document.documentElement.append(css);
  // Ya oscura de por sí (fondo con poca luz): invertirla la volvería clara.
  const revisar = () => {{
    // "rgb(r, g, b)" no trae alfa: es opaco (alfa 1).
    const fondo = e => {{ const [r, g, b, a = 1] = getComputedStyle(e).backgroundColor.match(/[\d.]+/g)?.map(Number) || [0, 0, 0, 0]; return [r, g, b, a]; }};
    let [r, g, b, a] = fondo(document.body || document.documentElement);
    if (!a) [r, g, b, a] = fondo(document.documentElement);
    if (a && 0.2126 * r + 0.7152 * g + 0.0722 * b < 128) css.remove();
  }};
  // Muchas webs (YouTube) aplican su tema oscuro tarde: se mira al cargar y otra vez poco después.
  addEventListener('DOMContentLoaded', revisar, {{ once: true }});
  addEventListener('load', () => {{ revisar(); setTimeout(revisar, 1500); }}, {{ once: true }});
  if (document.readyState === 'complete') {{ revisar(); setTimeout(revisar, 1500); }}
}})();"#
    )
}

/// Se inyecta en la barra y en cada página: el teclado lo recibe el WebView con foco, no tao.
pub fn atajos_js() -> String {
    format!(
        r#"window.addEventListener('keydown', e => {{
  let c;
  if ({DEVTOOLS} && (e.key === 'F12' || (e.{MODIFICADOR} && e.{MOD_DEVTOOLS} && e.key.toLowerCase() === 'i'))) c = 'devtools';
  else if (e.{MODIFICADOR} && !e.altKey && !e.shiftKey)
    c = {{ t: 'nueva', w: 'cerrar', l: 'url', o: 'abrir-archivo', {TECLA_HISTORIAL}: 'historial' }}[e.key.toLowerCase()];
  else if (e.{MODIFICADOR} && e.shiftKey && !e.altKey && e.key.toLowerCase() === 'n') c = 'incognito';
  if (c) {{ e.preventDefault(); e.stopPropagation(); window.ipc.postMessage(c); }}
}}, true);"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devtools_fuera_de_la_version_de_usuario() {
        assert_eq!(DEVTOOLS, cfg!(feature = "devtools"));
        assert!(atajos_js().contains(&format!("if ({DEVTOOLS} &&")));
    }
}
