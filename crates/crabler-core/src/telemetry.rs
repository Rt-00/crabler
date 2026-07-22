// crates/crabler-core/src/telemetry.rs
use std::time::Instant;

/// Guarda que registra duração ao ser dropada.
///
/// O padrão RAII evita o erro de esquecer o registro em um caminho de
/// early return — que é justamente onde as falhas acontecem e onde a
/// métrica mais importa.
pub struct Timer {
    name: &'static str,
    labels: Vec<(&'static str, String)>,
    start: Instant,
}

impl Timer {
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            labels: Vec::new(),
            start: Instant::now(),
        }
    }

    pub fn with_label(mut self, key: &'static str, value: impl Into<String>) -> Self {
        self.labels.push((key, value.into()));
        self
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        let elapsed = self.start.elapsed().as_secs_f64();
        metrics::histogram!(self.name, &self.labels).record(elapsed);
    }
}
