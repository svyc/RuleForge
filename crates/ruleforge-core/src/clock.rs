//! Relógio injetável para resultados reproduzíveis.

use std::time::SystemTime;

/// Fonte de tempo usada para carimbar artefatos.
pub trait Clock {
    /// Retorna o instante atual da fonte de tempo.
    fn now(&self) -> SystemTime;
}

/// Relógio de produção que lê a hora do sistema.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
}

/// Relógio que sempre retorna o instante fornecido.
#[derive(Debug, Clone, Copy)]
pub struct FixedClock(SystemTime);

impl FixedClock {
    /// Cria um relógio com um instante fixo.
    pub fn new(time: SystemTime) -> Self {
        Self(time)
    }
}

impl Clock for FixedClock {
    fn now(&self) -> SystemTime {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, UNIX_EPOCH};

    use super::{Clock, FixedClock};

    #[test]
    fn injected_clock_always_returns_the_supplied_instant() {
        let instant = UNIX_EPOCH + Duration::from_secs(1_796_032_800);
        let clock: &dyn Clock = &FixedClock::new(instant);

        assert_eq!(clock.now(), instant);
        assert_eq!(clock.now(), instant);
    }
}
