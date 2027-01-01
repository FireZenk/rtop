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

/// How much of something is taken, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Usage {
    pub used: u64,
    pub total: u64,
}

impl Usage {
    /// Used share, 0 to 100. Nothing out of nothing counts as 0.
    pub fn percent(self) -> f32 {
        match self.total {
            0 => 0.0,
            total => (self.used as f64 / total as f64 * 100.0) as f32,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Memory {
    pub ram: Usage,
    /// The total is 0 on a machine without swap.
    pub swap: Usage,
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
    pub memory: Option<Memory>,
}

/// Takes the snapshots. CPU usage is measured between two readings, so the handle lives as long
/// as the app does. The default one has no handle and reports neither CPU nor memory.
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
            system.refresh_memory();
            let memory = Memory {
                ram: Usage {
                    used: system.used_memory(),
                    total: system.total_memory(),
                },
                swap: Usage {
                    used: system.used_swap(),
                    total: system.total_swap(),
                },
            };
            snapshot.memory = (memory.ram.total > 0).then_some(memory);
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

    #[test]
    fn reads_memory_in_range() {
        let memory = Sampler::new().sample().memory.unwrap();
        assert!(memory.ram.used > 0);
        assert!(memory.ram.used <= memory.ram.total);
        assert!(memory.swap.used <= memory.swap.total);
    }

    #[test]
    fn percent_of_nothing_is_zero() {
        let percent = |used, total| Usage { used, total }.percent();
        assert_eq!(percent(0, 0), 0.0);
        assert_eq!(percent(1, 4), 25.0);
        assert_eq!(percent(u64::MAX, u64::MAX), 100.0);
    }
}
