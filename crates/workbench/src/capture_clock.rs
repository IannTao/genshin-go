//! Test/capture-only fixed wall-clock injection.
//!
//! Production leaves the environment variables unset and reads the real system
//! clock and local timezone. `scripts/capture-ui.ps1` sets both variables so
//! seeded playtime history and the running desktop host render identical dates,
//! session labels and summaries on any calendar day.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Unix seconds override for the native wall clock used by capture/tests.
pub const FIXED_CLOCK_ENV: &str = "GENSHIN_GO_FIXED_CLOCK";
/// Local UTC offset in seconds paired with [`FIXED_CLOCK_ENV`].
pub const FIXED_UTC_OFFSET_ENV: &str = "GENSHIN_GO_FIXED_UTC_OFFSET";

/// One parsed fixed wall-clock instant and its local timezone offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FixedClock {
    /// Wall-clock seconds since the Unix epoch.
    pub unix_seconds: u64,
    /// Local timezone offset east of UTC in seconds.
    pub utc_offset_seconds: i32,
}

impl FixedClock {
    /// Returns the fixed instant as a [`SystemTime`] for playtime samples.
    #[must_use]
    pub fn wall_clock(self) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(self.unix_seconds)
    }
}

/// Parses both capture clock variables; malformed or partial input means no override.
#[must_use]
pub fn parse_fixed_clock(
    seconds: Option<&str>,
    offset_seconds: Option<&str>,
) -> Option<FixedClock> {
    let unix_seconds = seconds?
        .trim()
        .parse::<i64>()
        .ok()
        .and_then(|value| u64::try_from(value).ok())?;
    let utc_offset_seconds = offset_seconds?
        .trim()
        .parse::<i32>()
        .ok()
        .filter(|offset| (-50_400..=50_400).contains(offset))?;
    Some(FixedClock {
        unix_seconds,
        utc_offset_seconds,
    })
}

/// Reads the capture/test fixed clock from the process environment.
#[must_use]
pub fn fixed_from_env() -> Option<FixedClock> {
    let seconds = std::env::var(FIXED_CLOCK_ENV).ok();
    let offset = std::env::var(FIXED_UTC_OFFSET_ENV).ok();
    parse_fixed_clock(seconds.as_deref(), offset.as_deref())
}

/// Resolves one wall-clock timestamp with an optional capture/test override.
#[must_use]
pub fn resolve_unix_seconds(system_now: u64, fixed: Option<FixedClock>) -> u64 {
    fixed.map_or(system_now, |clock| clock.unix_seconds)
}

/// Resolves one local UTC offset with an optional capture/test override.
#[must_use]
pub fn resolve_utc_offset(local_offset: i32, fixed: Option<FixedClock>) -> i32 {
    fixed.map_or(local_offset, |clock| clock.utc_offset_seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_complete_capture_clock_and_rejects_partial_or_invalid_input() {
        let parsed = parse_fixed_clock(Some("1798531380"), Some("28800"));
        assert_eq!(
            parsed,
            Some(FixedClock {
                unix_seconds: 1_798_531_380,
                utc_offset_seconds: 28_800,
            })
        );
        assert_eq!(
            parsed
                .map(FixedClock::wall_clock)
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|elapsed| elapsed.as_secs()),
            Some(1_798_531_380)
        );
        assert_eq!(parse_fixed_clock(None, Some("28800")), None);
        assert_eq!(parse_fixed_clock(Some("1798531380"), None), None);
        assert_eq!(parse_fixed_clock(Some("-1"), Some("28800")), None);
        assert_eq!(parse_fixed_clock(Some("abc"), Some("28800")), None);
        assert_eq!(parse_fixed_clock(Some("1798531380"), Some("999999")), None);
        assert_eq!(
            parse_fixed_clock(Some(" 1798531380 "), Some(" -18000 ")),
            Some(FixedClock {
                unix_seconds: 1_798_531_380,
                utc_offset_seconds: -18_000
            })
        );
    }

    #[test]
    fn resolvers_keep_production_values_without_override_and_use_capture_clock_with_it() {
        let fixed = parse_fixed_clock(Some("1798531380"), Some("28800"));
        assert_eq!(resolve_unix_seconds(42, None), 42);
        assert_eq!(resolve_utc_offset(3_600, None), 3_600);
        assert_eq!(resolve_unix_seconds(42, fixed), 1_798_531_380);
        assert_eq!(resolve_utc_offset(3_600, fixed), 28_800);
    }
}
