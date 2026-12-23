//! Everything rtop knows about the machine it runs on.

use std::thread;

use sysinfo::{MINIMUM_CPU_UPDATE_INTERVAL, System};

/// Facts that don't change while rtop is running.
#[derive(Debug, Clone)]
pub struct Host {
    pub name: String,
    pub os: String,
    pub arch: String,
}

impl Host {
    pub fn detect() -> Self {
        Self {
            name: System::host_name().unwrap_or_else(|_| "localhost".into()),
            os: System::long_os_version().unwrap_or_else(|_| std::env::consts::OS.into()),
            arch: System::cpu_arch(),
        }
    }
}

/// Readings taken on every tick. `None` means the platform doesn't report it.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub uptime: Option<u64>,
    /// Load average over the last 1, 5 and 15 minutes.
    pub load: Option<[f64; 3]>,
    /// Usage of the whole CPU, 0 to 100.
    pub cpu: Option<f32>,
    /// Usage of each logical core, 0 to 100. Empty if the platform doesn't report it.
    pub cores: Vec<f32>,
}

/// Takes the snapshots. CPU usage is measured between two readings, so the handle lives as long
/// as the app does. The default one has no handle and reports no CPU.
#[derive(Debug, Default)]
pub struct Sampler {
    system: Option<System>,
}

impl Sampler {
    /// Takes the baseline reading and waits just long enough for the first snapshot to be real.
    pub fn new() -> Self {
        let mut system = System::new().ok();
        if let Some(system) = &mut system {
            system.refresh_cpu_usage();
            thread::sleep(MINIMUM_CPU_UPDATE_INTERVAL);
        }
        Self { system }
    }

    pub fn sample(&mut self) -> Snapshot {
        let mut snapshot = Snapshot {
            uptime: System::uptime().ok(),
            load: System::load_average()
                .ok()
                .map(|load| [load.one, load.five, load.fifteen]),
            ..Snapshot::default()
        };
        if let Some(system) = &mut self.system {
            system.refresh_cpu_usage();
            snapshot.cores = system.cpus().iter().map(|cpu| cpu.usage()).collect();
            if !snapshot.cores.is_empty() {
                snapshot.cpu = Some(system.global_cpu_usage());
            }
        }
        snapshot
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_core_in_range() {
        let snapshot = Sampler::new().sample();
        assert!(!snapshot.cores.is_empty());
        for usage in snapshot.cores.into_iter().chain(snapshot.cpu) {
            assert!((0.0..=100.0).contains(&usage), "{usage} is out of range");
        }
    }
}
