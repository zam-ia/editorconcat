// SPDX-License-Identifier: AGPL-3.0-or-later
//! Opt-in, process-wide limits. Existing behaviour remains the default.
//! Do not mutate the environment after starting the editor.
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    Existing,
    Balanced,
    UltraLite,
}

impl Profile {
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "ultralite" | "ultra-lite" | "lite" => Self::UltraLite,
            "balanced" => Self::Balanced,
            _ => Self::Existing,
        }
    }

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

    pub fn reader_threads(self) -> u16 {
        match self {
            Self::Existing => 8,
            Self::Balanced => 4,
            Self::UltraLite => 2,
        }
    }

    /// Zero preserves FFmpeg automatic thread selection.
    pub fn export_threads(self) -> u16 {
        match self {
            Self::Existing => 0,
            Self::Balanced => 4,
            Self::UltraLite => 2,
        }
    }

    pub fn preview_quality(self) -> usize {
        if self == Self::UltraLite { 2 } else { 1 }
    }

    pub fn prefetch(self, normal: u32, moving: bool) -> u32 {
        match self {
            Self::Existing => normal,
            Self::Balanced => normal.min(if moving { 4 } else { 1 }),
            Self::UltraLite => normal.min(if moving { 2 } else { 0 }),
        }
    }

    pub fn proxy_wanted(self, width: u32, height: u32) -> bool {
        let pixels = u64::from(width) * u64::from(height);
        let full_hd = 1920 * 1080;
        match self {
            Self::UltraLite => pixels >= full_hd,
            _ => pixels > full_hd,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Profile;

    #[test]
    fn existing_retains_baseline() {
        let p = Profile::parse("invalid");
        assert_eq!(p, Profile::Existing);
        assert_eq!(p.cache_bytes(1024 * 1024 * 1024), 1024 * 1024 * 1024);
        assert_eq!(p.readers(8), 8);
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
        assert_eq!(p.reader_threads(), 4);
        assert_eq!(p.prefetch(8, true), 4);
        assert_eq!(p.preview_quality(), 1);
    }
}
