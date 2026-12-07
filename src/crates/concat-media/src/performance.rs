// SPDX-License-Identifier: AGPL-3.0-or-later
//! Opt-in, process-wide limits and conservative memory-pressure handling.
//! Existing behaviour remains the default. Do not mutate the environment
//! after starting the editor.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

/// Resource policy selected when the process starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    /// Original Concat limits.
    Existing,
    /// Moderate limits for an ordinary editing laptop.
    Balanced,
    /// Small caches and little concurrency for memory-constrained machines.
    UltraLite,
}

impl Profile {
    /// Parses a profile name, preserving existing behaviour for unknown names.
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "ultralite" | "ultra-lite" | "lite" => Self::UltraLite,
            "balanced" => Self::Balanced,
            _ => Self::Existing,
        }
    }

    /// Returns the process profile selected through `CONCAT_PERFORMANCE`.
    pub fn current() -> Self {
        static PROFILE: OnceLock<Profile> = OnceLock::new();
        *PROFILE.get_or_init(|| {
            let value = std::env::var("CONCAT_PERFORMANCE").unwrap_or_default();
            let profile = Self::parse(&value);
            log::info!("performance profile: {profile:?}");
            profile
        })
    }

    /// Limits the cache budget, not total process memory.
    pub fn cache_bytes(self, requested: usize) -> usize {
        let cap = match self {
            Self::Existing => usize::MAX,
            Self::Balanced => 512 * 1024 * 1024,
            Self::UltraLite => 256 * 1024 * 1024,
        };
        requested.min(cap)
    }

    /// Warm reader target, not a hard global semaphore.
    pub fn readers(self, requested: usize) -> usize {
        requested.min(match self {
            Self::Existing => usize::MAX,
            Self::Balanced => 4,
            Self::UltraLite => 2,
        })
    }

    /// Maximum number of shared preview/prefetch workers.
    pub fn prefetch_workers(self, requested: usize) -> usize {
        requested.max(1).min(match self {
            Self::Existing => usize::MAX,
            Self::Balanced => 2,
            Self::UltraLite => 1,
        })
    }

    /// Decode threads used inside one media reader.
    pub fn reader_threads(self) -> u16 {
        match self {
            Self::Existing => 8,
            Self::Balanced => 4,
            Self::UltraLite => 2,
        }
    }

    /// Zero preserves FFmpeg automatic thread selection.
    /// Encoder threads used during export.
    pub fn export_threads(self) -> u16 {
        match self {
            Self::Existing => 0,
            Self::Balanced => 4,
            Self::UltraLite => 2,
        }
    }

    /// Preview downscale level, where one is full quality and two is half.
    pub fn preview_quality(self) -> usize {
        if self == Self::UltraLite { 2 } else { 1 }
    }

    /// Limits the number of frames decoded ahead of the playhead.
    pub fn prefetch(self, normal: u32, moving: bool) -> u32 {
        match self {
            Self::Existing => normal,
            Self::Balanced => normal.min(if moving { 4 } else { 1 }),
            Self::UltraLite => normal.min(if moving { 2 } else { 0 }),
        }
    }

    /// Whether a source of this size should get a proxy automatically.
    pub fn proxy_wanted(self, width: u32, height: u32) -> bool {
        let pixels = u64::from(width) * u64::from(height);
        let full_hd = 1920 * 1080;
        match self {
            Self::UltraLite => pixels >= full_hd,
            _ => pixels > full_hd,
        }
    }
}

/// Current physical-memory pressure, with hysteresis between refreshes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum MemoryPressure {
    /// Enough physical memory is available for the selected profile.
    Normal = 0,
    /// Background work and caches should be reduced.
    Low = 1,
    /// Decode-ahead should stop and caches should be released immediately.
    Critical = 2,
}

impl MemoryPressure {
    /// Cache bytes that may remain populated at this pressure level.
    pub fn cache_bytes(self, requested: usize) -> usize {
        match self {
            Self::Normal => requested,
            // Source and treated caches apply this cap independently, so
            // 48 MiB each keeps the pool at roughly 96 MiB in total.
            Self::Low => requested.min(48 * 1024 * 1024),
            Self::Critical => 0,
        }
    }

    /// Idle age after which readers should be closed.
    pub fn reader_idle(self) -> std::time::Duration {
        match self {
            Self::Normal => std::time::Duration::from_secs(10),
            Self::Low => std::time::Duration::from_secs(3),
            Self::Critical => std::time::Duration::ZERO,
        }
    }
}

/// A physical-memory sample returned by the operating system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemorySnapshot {
    /// Installed physical memory in bytes.
    pub total: u64,
    /// Physical memory immediately available in bytes.
    pub available: u64,
}

static MEMORY_PRESSURE: AtomicU8 = AtomicU8::new(MemoryPressure::Normal as u8);

/// Returns the last pressure level sampled by [`refresh_memory_pressure`].
pub fn memory_pressure() -> MemoryPressure {
    match MEMORY_PRESSURE.load(Ordering::Relaxed) {
        1 => MemoryPressure::Low,
        2 => MemoryPressure::Critical,
        _ => MemoryPressure::Normal,
    }
}

/// Samples physical memory and updates the pressure level with hysteresis.
///
/// The critical threshold deliberately matches the P0 safety rule used by
/// the Windows diagnostics: below one GiB, starting another decoder can push
/// a 16 GiB laptop into sustained paging and make the UI appear frozen.
pub fn refresh_memory_pressure() -> Option<(MemorySnapshot, MemoryPressure)> {
    let snapshot = physical_memory()?;
    let before = memory_pressure();
    let after = pressure_after(before, snapshot);
    MEMORY_PRESSURE.store(after as u8, Ordering::Relaxed);
    if after != before {
        log::warn!(
            "memory pressure changed: {before:?} -> {after:?} (available {:.1} MiB of {:.1} MiB)",
            snapshot.available as f64 / 1024.0 / 1024.0,
            snapshot.total as f64 / 1024.0 / 1024.0
        );
    }
    Some((snapshot, after))
}

fn pressure_after(before: MemoryPressure, memory: MemorySnapshot) -> MemoryPressure {
    const GIB: u64 = 1024 * 1024 * 1024;
    if memory.total == 0 {
        return before;
    }
    let percent = memory.available.saturating_mul(100) / memory.total;
    match before {
        MemoryPressure::Normal => {
            if memory.available < GIB || percent < 6 {
                MemoryPressure::Critical
            } else if memory.available < 2 * GIB || percent < 12 {
                MemoryPressure::Low
            } else {
                MemoryPressure::Normal
            }
        }
        MemoryPressure::Low => {
            if memory.available < GIB || percent < 6 {
                MemoryPressure::Critical
            } else if memory.available >= 3 * GIB && percent >= 16 {
                MemoryPressure::Normal
            } else {
                MemoryPressure::Low
            }
        }
        MemoryPressure::Critical => {
            if memory.available >= 2 * GIB && percent >= 12 {
                MemoryPressure::Low
            } else {
                MemoryPressure::Critical
            }
        }
    }
}

#[cfg(windows)]
fn physical_memory() -> Option<MemorySnapshot> {
    #[repr(C)]
    struct Status {
        length: u32,
        load: u32,
        total_phys: u64,
        avail_phys: u64,
        total_page_file: u64,
        avail_page_file: u64,
        total_virtual: u64,
        avail_virtual: u64,
        avail_extended_virtual: u64,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(status: *mut Status) -> i32;
    }

    let mut status = Status {
        length: std::mem::size_of::<Status>() as u32,
        load: 0,
        total_phys: 0,
        avail_phys: 0,
        total_page_file: 0,
        avail_page_file: 0,
        total_virtual: 0,
        avail_virtual: 0,
        avail_extended_virtual: 0,
    };
    // SAFETY: `status` is writable, correctly sized, and lives for the call.
    (unsafe { GlobalMemoryStatusEx(&raw mut status) } != 0).then_some(MemorySnapshot {
        total: status.total_phys,
        available: status.avail_phys,
    })
}

#[cfg(unix)]
fn physical_memory() -> Option<MemorySnapshot> {
    // SAFETY: `sysconf` has no pointer arguments and these names are valid.
    let (pages, available, size) = unsafe {
        (
            libc::sysconf(libc::_SC_PHYS_PAGES),
            libc::sysconf(libc::_SC_AVPHYS_PAGES),
            libc::sysconf(libc::_SC_PAGESIZE),
        )
    };
    if pages <= 0 || available < 0 || size <= 0 {
        return None;
    }
    Some(MemorySnapshot {
        total: (pages as u64).saturating_mul(size as u64),
        available: (available as u64).saturating_mul(size as u64),
    })
}

#[cfg(not(any(windows, unix)))]
fn physical_memory() -> Option<MemorySnapshot> {
    None
}

#[cfg(test)]
mod tests {
    use super::{MemoryPressure, MemorySnapshot, Profile, pressure_after};

    #[test]
    fn existing_retains_baseline() {
        let p = Profile::parse("invalid");
        assert_eq!(p, Profile::Existing);
        assert_eq!(p.cache_bytes(1024 * 1024 * 1024), 1024 * 1024 * 1024);
        assert_eq!(p.readers(8), 8);
        assert_eq!(p.prefetch_workers(8), 8);
        assert_eq!(p.reader_threads(), 8);
        assert_eq!(p.export_threads(), 0);
        assert_eq!(p.prefetch(8, true), 8);
        assert!(!p.proxy_wanted(1920, 1080));
    }

    #[test]
    fn lite_limits_without_increasing_small_budgets() {
        let p = Profile::parse(" Ultra-Lite ");
        assert_eq!(p, Profile::UltraLite);
        assert_eq!(p.cache_bytes(1024 * 1024 * 1024), 256 * 1024 * 1024);
        assert_eq!(p.cache_bytes(16), 16);
        assert_eq!(p.readers(8), 2);
        assert_eq!(p.readers(1), 1);
        assert_eq!(p.prefetch_workers(8), 1);
        assert_eq!(p.reader_threads(), 2);
        assert_eq!(p.export_threads(), 2);
        assert_eq!(p.preview_quality(), 2);
        assert_eq!(p.prefetch(8, true), 2);
        assert_eq!(p.prefetch(2, false), 0);
        assert!(p.proxy_wanted(1920, 1080));
        assert!(p.proxy_wanted(1080, 1920));
        assert!(!p.proxy_wanted(1280, 720));
        assert!(!p.proxy_wanted(0, 0));
    }

    #[test]
    fn balanced_is_intermediate() {
        let p = Profile::parse("balanced");
        assert_eq!(p.cache_bytes(1024 * 1024 * 1024), 512 * 1024 * 1024);
        assert_eq!(p.readers(8), 4);
        assert_eq!(p.prefetch_workers(8), 2);
        assert_eq!(p.reader_threads(), 4);
        assert_eq!(p.prefetch(8, true), 4);
        assert_eq!(p.preview_quality(), 1);
    }

    #[test]
    fn memory_pressure_has_hysteresis() {
        const GIB: u64 = 1024 * 1024 * 1024;
        let sample = |available| MemorySnapshot {
            total: 16 * GIB,
            available,
        };
        assert_eq!(
            pressure_after(MemoryPressure::Normal, sample(900 * 1024 * 1024)),
            MemoryPressure::Critical
        );
        assert_eq!(
            pressure_after(MemoryPressure::Critical, sample(1500 * 1024 * 1024)),
            MemoryPressure::Critical,
            "critical does not flap at the entry threshold"
        );
        assert_eq!(
            pressure_after(MemoryPressure::Critical, sample(2 * GIB)),
            MemoryPressure::Low
        );
        assert_eq!(
            pressure_after(MemoryPressure::Low, sample(2500 * 1024 * 1024)),
            MemoryPressure::Low,
            "low needs a healthy margin before returning to normal"
        );
        assert_eq!(
            pressure_after(MemoryPressure::Low, sample(3 * GIB)),
            MemoryPressure::Normal
        );
    }
}
