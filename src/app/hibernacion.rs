//! Hibernación de pestañas inactivas para liberar memoria.

use super::App;
use std::time::{Duration, Instant};

// Hibernación: una pestaña no activa pierde su WebView (y su RAM) si cumple cualquiera de las dos.
pub const TIEMPO_INACTIVIDAD: Duration = Duration::from_secs(10 * 60);

pub const MAX_DESPIERTAS: usize = 5; // incluye la activa

/// Índices a hibernar: nunca la activa; las despiertas que superen el tiempo de inactividad,
/// y además las de uso más antiguo mientras haya más de MAX_DESPIERTAS.
pub fn a_hibernar(estado: &[(bool, Instant)], activa: usize, ahora: Instant) -> Vec<usize> {
    let mut candidatas: Vec<usize> = (0..estado.len()).filter(|&i| i != activa && estado[i].0).collect();
    candidatas.sort_by_key(|&i| estado[i].1); // más antigua primero
    let exceso = (candidatas.len() + 1).saturating_sub(MAX_DESPIERTAS); // +1 = la activa
    candidatas
        .into_iter()
        .enumerate()
        .filter(|&(n, i)| n < exceso || ahora.duration_since(estado[i].1) >= TIEMPO_INACTIVIDAD)
        .map(|(_, i)| i)
        .collect()
}

/// Cuándo caduca la próxima pestaña despierta no activa (None = nada que vigilar).
pub fn proxima_hibernacion(estado: &[(bool, Instant)], activa: usize) -> Option<Instant> {
    (0..estado.len())
        .filter(|&i| i != activa && estado[i].0)
        .map(|i| estado[i].1 + TIEMPO_INACTIVIDAD)
        .min()
}

impl App {
    /// Drop del WebView = el motor libera su memoria. La pestaña conserva id, url y título.
    pub fn hibernar(&mut self) {
        let victimas = a_hibernar(&self.estado(), self.activa, Instant::now());
        for &i in &victimas {
            self.pestanas[i].webview = None;
        }
        if !victimas.is_empty() {
            self.pintar();
        }
    }

    pub fn proxima_hibernacion(&self) -> Option<Instant> {
        proxima_hibernacion(&self.estado(), self.activa)
    }

    /// (despierta, ultimo_uso) por pestaña: lo único que necesita la política de hibernación.
    pub fn estado(&self) -> Vec<(bool, Instant)> {
        self.pestanas.iter().map(|p| (p.webview.is_some(), p.ultimo_uso)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn hibernacion_por_inactividad() {
        let t0 = Instant::now();
        let min = |m: u64| t0 + Duration::from_secs(m * 60);
        // 0: activa vieja, 1: despierta vieja, 2: despierta reciente, 3: ya dormida y vieja
        let estado = [(true, min(0)), (true, min(0)), (true, min(9)), (false, min(0))];
        let ahora = min(10);
        assert_eq!(a_hibernar(&estado, 0, ahora), vec![1]); // la activa nunca; la dormida ya no cuenta
        assert_eq!(proxima_hibernacion(&estado, 0), Some(min(10)));
        assert_eq!(proxima_hibernacion(&[(true, min(0))], 0), None); // solo la activa: sin despertador
    }

    #[test]
    fn hibernacion_por_limite() {
        let t0 = Instant::now();
        let s = |n: u64| t0 + Duration::from_secs(n);
        // 7 despiertas recientes con límite 5: se duermen las 2 de uso más antiguo, sin tocar la activa (la más antigua).
        let estado: Vec<_> = (0..7).map(|n| (true, s(n))).collect();
        let mut v = a_hibernar(&estado, 0, s(60));
        v.sort();
        assert_eq!(v, vec![1, 2]);
        assert_eq!(MAX_DESPIERTAS, 5, "el test asume el límite por defecto");
    }
}
