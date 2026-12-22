//! Everything rtop knows about the machine it runs on.

use sysinfo::System;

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
}

impl Snapshot {
    pub fn take() -> Self {
        Self {
            uptime: System::uptime().ok(),
            load: System::load_average()
                .ok()
                .map(|load| [load.one, load.five, load.fifteen]),
        }
    }
}
