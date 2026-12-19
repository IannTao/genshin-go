use super::*;

#[test]
fn profile_snapshot_times_use_utc8_relative_age_and_stale_threshold() -> Result<(), String> {
    const CAPTURED_MS: i64 = 1_760_000_000_000;

    let stale = snapshot_time_at(CAPTURED_MS, CAPTURED_MS + 400 * 24 * 60 * 60 * 1000)
        .ok_or("stale snapshot time")?;
    assert_eq!(stale.display, "2025-10-09 16:53（UTC+8）");
    assert_eq!(stale.relative, "1 年前");
    assert!(stale.stale);
    assert!(!stale.display.contains("+00:00"));

    let fresh = snapshot_time_at(CAPTURED_MS, CAPTURED_MS + 2 * 60 * 60 * 1000)
        .ok_or("fresh snapshot time")?;
    assert_eq!(fresh.relative, "2 小时前");
    assert!(!fresh.stale);

    let just_now =
        snapshot_time_at(CAPTURED_MS, CAPTURED_MS + 30 * 1000).ok_or("just-now snapshot time")?;
    assert_eq!(just_now.relative, "刚刚");
    assert!(!just_now.stale);

    let boundary = snapshot_time_at(CAPTURED_MS, CAPTURED_MS + STALE_AFTER_MS)
        .ok_or("boundary snapshot time")?;
    assert_eq!(boundary.relative, "1 天前");
    assert!(boundary.stale);
    Ok(())
}
