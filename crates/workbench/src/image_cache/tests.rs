use super::*;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::{
    fs,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

const PNG_BASE64: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAAC0lEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

struct TempDir {
    root: PathBuf,
}

impl TempDir {
    fn new(name: &str) -> Result<Self, String> {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_nanos();
        // A short system-temp root keeps the atomic-write temp names under the
        // Windows MAX_PATH limit; a deep `CARGO_MANIFEST_DIR/target` path pushes
        // the 68-character object names past it.
        let root =
            std::env::temp_dir().join(format!("gg-img-{name}-{}-{unique}", std::process::id()));
        fs::create_dir_all(&root).map_err(|error| format!("{}：{error}", root.display()))?;
        Ok(Self { root })
    }

    fn root(&self) -> PathBuf {
        self.root.clone()
    }

    fn index_path(&self) -> PathBuf {
        self.root.join(INDEX_FILE)
    }

    fn objects_dir(&self) -> PathBuf {
        self.root.join(OBJECTS_DIR)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn png() -> Result<Vec<u8>, String> {
    STANDARD
        .decode(PNG_BASE64)
        .map_err(|error| error.to_string())
}

fn placeholder() -> Placeholder {
    Placeholder::new(ImageCategory::Character)
        .with_element(ImageElement::Pyro)
        .with_rarity(5)
}

fn read_index(temp: &TempDir) -> Result<IndexFile, String> {
    match fs::read(temp.index_path()) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|error| error.to_string()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(IndexFile::default()),
        Err(error) => Err(error.to_string()),
    }
}

fn cache_with(temp: &TempDir, origin: Option<TrustedOrigin>) -> ImageCache {
    let policy = origin.map_or(OriginPolicy::Production, OriginPolicy::Loopback);
    ImageCache::open_with(&temp.root(), policy, None)
}

async fn store_image(cache: &ImageCache, url: &str, bytes: &[u8], now: u64) -> ImageOutcome {
    let bytes = bytes.to_vec();
    cache
        .load_with(
            url,
            placeholder(),
            now,
            move |_url| async move { Ok(bytes) },
        )
        .await
}

#[test]
fn cache_key_matches_the_standard_abc_vector() {
    assert_eq!(
        cache_key("abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn supported_limits_match_the_settings_choices() {
    assert_eq!(
        CacheLimit::ALL.map(CacheLimit::megabytes),
        [128, 256, 512, 1024]
    );
    assert_eq!(CacheLimit::DEFAULT, CacheLimit::Mb256);
    for limit in CacheLimit::ALL {
        assert_eq!(CacheLimit::from_megabytes(limit.megabytes()), Some(limit));
    }
    assert_eq!(CacheLimit::from_megabytes(300), None);
    for limit in CacheLimit::ALL {
        assert_eq!(
            CacheLimit::from_bytes(limit.megabytes().saturating_mul(megabyte())),
            Some(limit)
        );
    }
}

#[test]
fn origin_policy_disables_empty_invalid_and_explicit_off_values() {
    assert!(matches!(policy_from_value(""), OriginPolicy::Disabled));
    assert!(matches!(policy_from_value(" off "), OriginPolicy::Disabled));
    assert!(matches!(policy_from_value("none"), OriginPolicy::Disabled));
    assert!(matches!(
        policy_from_value("ftp://127.0.0.1:9000"),
        OriginPolicy::Disabled
    ));
    assert!(matches!(
        policy_from_value("https://example.com"),
        OriginPolicy::Disabled
    ));
    assert!(matches!(
        policy_from_value("http://127.0.0.1:9000"),
        OriginPolicy::Loopback(_)
    ));
}

#[test]
fn placeholder_uses_element_rarity_and_category() {
    let svg = placeholder().svg();
    assert!(svg.starts_with("<svg xmlns="));
    assert!(svg.contains("火"));
    assert!(svg.contains("角"));
    assert!(svg.contains("#B83424"));
    assert!(svg.contains("#C89B3C"));
    assert!(svg.contains("5 星"));
    let plain = Placeholder::new(ImageCategory::Achievement).svg();
    assert!(plain.contains("成"));
    assert!(!plain.contains("星"));
}

fn srgb_luminance(hex: &str) -> Result<f64, String> {
    let hex = hex.strip_prefix('#').ok_or("expected hex color")?;
    if hex.len() != 6 {
        return Err(format!("expected 6-digit hex color: {hex}"));
    }
    let channel = |range: std::ops::Range<usize>| -> Result<f64, String> {
        let value = u8::from_str_radix(&hex[range], 16).map_err(|error| error.to_string())?;
        let scaled = f64::from(value) / 255.0;
        Ok(if scaled <= 0.04045 {
            scaled / 12.92
        } else {
            ((scaled + 0.055) / 1.055).powf(2.4)
        })
    };
    let r = channel(0..2)?;
    let g = channel(2..4)?;
    let b = channel(4..6)?;
    Ok(0.2126 * r + 0.7152 * g + 0.0722 * b)
}

fn contrast_ratio(foreground: &str, background: &str) -> Result<f64, String> {
    let light = srgb_luminance(foreground)?;
    let dark = srgb_luminance(background)?;
    let (hi, lo) = if light >= dark {
        (light, dark)
    } else {
        (dark, light)
    };
    Ok((hi + 0.05) / (lo + 0.05))
}

#[test]
fn placeholder_svg_meets_wcag_aa_contrast_and_bounds() -> Result<(), String> {
    for meta in CATEGORY_METADATA {
        let ratio = contrast_ratio("#FFFFFF", meta.accent)?;
        assert!(
            ratio >= 4.5,
            "category {} accent {} contrast {ratio:.2} < 4.5",
            meta.label,
            meta.accent
        );
    }
    for meta in ELEMENT_METADATA {
        let ratio = contrast_ratio("#FFFFFF", meta.color)?;
        assert!(
            ratio >= 4.5,
            "element {} color {} contrast {ratio:.2} < 4.5",
            meta.label,
            meta.color
        );
    }
    for rarity in [None, Some(1), Some(2), Some(3), Some(4), Some(5)] {
        let (background, _frame) = rarity_palette(rarity);
        for ink in ["#FFFFFF", "#F8FAFC"] {
            let ratio = contrast_ratio(ink, background)?;
            assert!(
                ratio >= 4.5,
                "rarity {rarity:?} ink {ink} on {background} contrast {ratio:.2} < 4.5"
            );
        }
    }
    let svg = placeholder().svg();
    assert!(!svg.contains("rx=\"26\""));
    assert!(svg.contains("rx=\"10\""));
    assert!(svg.contains("font-size=\"52\""));
    for tiny in [
        "font-size=\"11\"",
        "font-size=\"12\"",
        "font-size=\"13\"",
        "font-size=\"14\"",
    ] {
        assert!(!svg.contains(tiny), "unexpected micro-text {tiny} in {svg}");
    }
    Ok(())
}

#[tokio::test]
async fn unsupported_urls_never_start_a_request() -> Result<(), String> {
    let temp = TempDir::new("unsupported")?;
    let cache = cache_with(&temp, None);
    let calls = Arc::new(AtomicUsize::new(0));
    let file = png()?;
    let urls = [
        "http://upload-os-bbs.mihoyo.com/a.png",
        "https://example.com/a.png",
        "https://mihoyo.com.evil.example/a.png",
        "https://evil-mihoyo.com/a.png",
        "file:///C:/a.png",
        "not a url",
    ];
    for url in urls {
        let calls = calls.clone();
        let file = file.clone();
        let outcome = cache
            .load_with(url, placeholder(), 1_000, move |_url| async move {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok(file)
            })
            .await;
        assert!(outcome.is_placeholder(), "{url} 不应被加载");
        let expected = if Url::parse(url).is_err() {
            ImageFailure::InvalidUrl
        } else {
            ImageFailure::OriginRejected
        };
        assert_eq!(outcome.failure(), Some(expected), "{url} 诊断分类错误");
    }
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert_eq!(cache.used_bytes(), 0);
    Ok(())
}

#[tokio::test]
async fn trusted_https_and_injected_loopback_origin_are_allowed() -> Result<(), String> {
    let temp = TempDir::new("allowed")?;
    let cache = cache_with(&temp, None);
    let file = png()?;
    let outcome = cache
        .load_with(
            "https://upload-os-bbs.mihoyo.com/a.png",
            placeholder(),
            1_000,
            |_url| {
                let file = file.clone();
                async move { Ok(file) }
            },
        )
        .await;
    assert!(outcome.cached_path().is_some());

    let origin = TrustedOrigin::from_origin_str("http://127.0.0.1:9000").ok_or("回环源应可用")?;
    let loopback = cache_with(&temp, Some(origin));
    let allowed = loopback
        .load_with(
            "http://127.0.0.1:9000/a.png",
            placeholder(),
            1_000,
            |_url| {
                let file = file.clone();
                async move { Ok(file) }
            },
        )
        .await;
    assert!(allowed.cached_path().is_some());
    for url in [
        "http://127.0.0.1:9001/a.png",
        "http://localhost:9000/a.png",
        "https://127.0.0.1:9000/a.png",
    ] {
        let rejected = loopback
            .load_with(url, placeholder(), 1_000, |_url| async {
                Err(HttpError::Response)
            })
            .await;
        assert!(rejected.is_placeholder(), "{url} 不应被注入源允许");
        assert_eq!(rejected.failure(), Some(ImageFailure::OriginRejected));
    }
    assert!(
        TrustedOrigin::from_origin_str("https://example.com").is_none(),
        "非回环注入源必须被拒绝"
    );
    assert!(
        TrustedOrigin::from_origin_str("ftp://127.0.0.1:9000").is_none(),
        "注入源只允许 http(s)"
    );
    Ok(())
}

#[tokio::test]
async fn disabled_policy_never_fetches_trusted_urls() -> Result<(), String> {
    let temp = TempDir::new("disabled")?;
    let cache = ImageCache::open_with(&temp.root(), OriginPolicy::Disabled, None);
    let file = png()?;
    let calls = Arc::new(AtomicUsize::new(0));
    let calls_for_fetch = calls.clone();
    let outcome = cache
        .load_with(
            "https://upload-os-bbs.mihoyo.com/a.png",
            placeholder(),
            1_000,
            move |_url| async move {
                calls_for_fetch.fetch_add(1, Ordering::SeqCst);
                Ok(file)
            },
        )
        .await;
    assert!(outcome.is_placeholder());
    assert_eq!(outcome.failure(), Some(ImageFailure::OriginDisabled));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    Ok(())
}

#[tokio::test]
async fn successful_load_persists_and_reuses_the_disk_cache() -> Result<(), String> {
    let temp = TempDir::new("persist")?;
    let cache = cache_with(&temp, None);
    let file = png()?;
    let url = "https://upload-os-bbs.mihoyo.com/persist.png";
    let first = cache
        .load_with(url, placeholder(), 1_000, |_url| {
            let file = file.clone();
            async move { Ok(file) }
        })
        .await;
    let path = first.cached_path().ok_or("首次加载应落盘")?.to_owned();
    assert!(path.is_file());
    assert_eq!(cache.used_bytes(), file.len() as u64);
    assert_eq!(read_index(&temp)?.entries[url].last_accessed, 1_000);

    let calls = Arc::new(AtomicUsize::new(0));
    let calls_for_fetch = calls.clone();
    let second = cache
        .load_with(url, placeholder(), 2_000, move |_url| async move {
            calls_for_fetch.fetch_add(1, Ordering::SeqCst);
            Err(HttpError::Response)
        })
        .await;
    assert_eq!(second.cached_path(), Some(path.as_path()));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert_eq!(
        cache.inner.persist_writes.load(Ordering::SeqCst),
        1,
        "cache hit must not synchronously rewrite the whole index"
    );
    assert_eq!(
        read_index(&temp)?.entries[url].last_accessed,
        1_000,
        "disk index waits for the batched flush"
    );

    let reopened = cache_with(&temp, None);
    assert_eq!(reopened.used_bytes(), file.len() as u64);
    assert_eq!(read_index(&temp)?.entries[url].last_accessed, 1_000);
    cache.flush()?;
    assert_eq!(
        cache.inner.persist_writes.load(Ordering::SeqCst),
        2,
        "flush persists the batched access timestamp once"
    );
    assert_eq!(read_index(&temp)?.entries[url].last_accessed, 2_000);
    Ok(())
}

#[tokio::test]
async fn official_game_record_icon_urls_are_cached_under_hashed_url_keys() -> Result<(), String> {
    let temp = TempDir::new("official-icons")?;
    let cache = cache_with(&temp, None);
    let file = png()?;
    let urls = [
        (
            "https://upload-os-bbs.mihoyo.com/game_record/genshin/character_icon/UI_AvatarIcon_Ayaka.png",
            "7f6462d2859a2429d749cae500b01e01b501c870ca4ec52c4e17b34cb59e7b1d",
        ),
        (
            "https://upload-os-bbs.mihoyo.com/game_record/genshin/equip/UI_EquipIcon_Sword_Blunt.png",
            "72ac1e7a7e71e86808bfd905db0d78bf9cc1977bdddb14bf06397892f7abc540",
        ),
        (
            "https://upload-os-bbs.mihoyo.com/game_record/genshin/equip/UI_RelicIcon_10001_4.png",
            "46a444ca39f666984e0b73043dd57b77830b884d0859ccc214dc75295e4610a6",
        ),
        (
            "https://upload-os-bbs.mihoyo.com/game_record/genshin/equip/UI_ItemIcon_202.png",
            "98aadead37ed0d282aec3667b0887c0afa764751b1360ac28b2546606346209e",
        ),
        (
            "https://upload-os-bbs.mihoyo.com/game_record/genshin/equip/UI_RelicIcon_14001_4.png",
            "9855d0f4d948e4727bf6c8cd095a608eb00b9356df9d4147bd581884fbbe4b55",
        ),
        (
            "https://upload-os-bbs.mihoyo.com/game_record/genshin/character_icon/UI_AvatarIcon_PlayerGirl.png",
            "5a2c1b6d9e0a47c1d60cc1949357a1f5fcfca096c59493488ca13a4188ebcc26",
        ),
    ];
    for (index, (url, expected_key)) in urls.iter().enumerate() {
        assert_eq!(cache_key(url), *expected_key);
        let outcome = store_image(&cache, url, &file, 1_000 + index as u64).await;
        let path = outcome
            .cached_path()
            .ok_or_else(|| format!("{url} should be allowed and cached"))?;
        assert_eq!(
            path.file_name().and_then(|name| name.to_str()),
            Some(format!("{expected_key}.png").as_str())
        );
        assert_eq!(read_index(&temp)?.entries[*url].bytes, file.len() as u64);
    }
    assert_eq!(cache.used_bytes(), file.len() as u64 * urls.len() as u64);

    let reopened = cache_with(&temp, None);
    for (url, _) in urls {
        let hit = reopened
            .load_with(url, placeholder(), 2_000, |_url| async {
                Err(HttpError::Response)
            })
            .await;
        assert!(
            hit.cached_path().is_some(),
            "{url} should hit the disk cache after reopening"
        );
    }
    Ok(())
}

#[tokio::test]
async fn concurrent_same_icon_loads_reuse_one_cached_object() -> Result<(), String> {
    let temp = TempDir::new("concurrent")?;
    let cache = cache_with(&temp, None);
    let file = png()?;
    let calls = Arc::new(AtomicUsize::new(0));
    let url =
        "https://upload-os-bbs.mihoyo.com/game_record/genshin/equip/UI_EquipIcon_Sword_Dawn.png";
    let (first, second) = tokio::join!(
        cache.load_with(url, placeholder(), 1_000, {
            let calls = calls.clone();
            |_url| {
                let file = file.clone();
                async move {
                    calls.fetch_add(1, Ordering::SeqCst);
                    tokio::time::sleep(std::time::Duration::from_millis(30)).await;
                    Ok(file)
                }
            }
        }),
        cache.load_with(url, placeholder(), 1_000, {
            let calls = calls.clone();
            |_url| {
                let file = file.clone();
                async move {
                    calls.fetch_add(1, Ordering::SeqCst);
                    tokio::time::sleep(std::time::Duration::from_millis(30)).await;
                    Ok(file)
                }
            }
        })
    );
    let first_path = first
        .cached_path()
        .ok_or("first load should cache")?
        .to_owned();
    let second_path = second
        .cached_path()
        .ok_or("second load should cache")?
        .to_owned();
    assert_eq!(first_path, second_path);
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "same-url in-flight loads must share one fetch"
    );
    assert!(first_path.is_file());
    assert_eq!(cache.used_bytes(), file.len() as u64);
    assert_eq!(object_files(&temp.objects_dir()).len(), 1);
    Ok(())
}

#[tokio::test]
async fn failed_or_invalid_downloads_show_the_placeholder() -> Result<(), String> {
    let temp = TempDir::new("fallback")?;
    let cache = cache_with(&temp, None);
    let invalid = cache
        .load_with(
            "https://upload-os-bbs.mihoyo.com/bad.png",
            placeholder(),
            1_000,
            |_url| async { Ok(b"<html>not an image</html>".to_vec()) },
        )
        .await;
    assert!(invalid.is_placeholder());
    assert_eq!(invalid.failure(), Some(ImageFailure::Decode));
    let offline = cache
        .load_with(
            "https://upload-os-bbs.mihoyo.com/offline.png",
            placeholder(),
            1_000,
            |_url| async { Err(HttpError::Connect) },
        )
        .await;
    assert!(offline.is_placeholder());
    assert_eq!(offline.failure(), Some(ImageFailure::Offline));
    let timeout = cache
        .load_with(
            "https://upload-os-bbs.mihoyo.com/timeout.png",
            placeholder(),
            1_000,
            |_url| async { Err(HttpError::Timeout) },
        )
        .await;
    assert_eq!(timeout.failure(), Some(ImageFailure::Timeout));
    let status = cache
        .load_with(
            "https://upload-os-bbs.mihoyo.com/status.png",
            placeholder(),
            1_000,
            |_url| async { Err(HttpError::Status(500)) },
        )
        .await;
    assert_eq!(status.failure(), Some(ImageFailure::HttpStatus(500)));
    let truncated = cache
        .load_with(
            "https://upload-os-bbs.mihoyo.com/truncated.png",
            placeholder(),
            1_000,
            |_url| async { Ok(b"\x89PNG\r\n\x1a\n".to_vec()) },
        )
        .await;
    assert!(truncated.is_placeholder(), "损坏图片应静默回退");
    assert_eq!(truncated.failure(), Some(ImageFailure::Decode));
    assert_eq!(cache.used_bytes(), 0);
    assert!(read_index(&temp)?.entries.is_empty());
    Ok(())
}

#[tokio::test]
async fn over_capacity_evicts_the_least_recently_used_image() -> Result<(), String> {
    let temp = TempDir::new("lru")?;
    let file = png()?;
    let limit = file.len() as u64 * 2;
    let cache = ImageCache::open_with(&temp.root(), OriginPolicy::Production, Some(limit));
    let urls = [
        "https://upload-os-bbs.mihoyo.com/a.png",
        "https://upload-os-bbs.mihoyo.com/b.png",
        "https://upload-os-bbs.mihoyo.com/c.png",
    ];
    for (index, url) in urls.iter().enumerate() {
        let outcome = store_image(&cache, url, &file, 1_000 + index as u64).await;
        assert!(outcome.cached_path().is_some());
    }
    let _ = store_image(&cache, urls[0], &file, 3_000).await;
    let outcome = store_image(&cache, urls[2], &file, 4_000).await;
    assert!(outcome.cached_path().is_some());
    assert!(cache.used_bytes() <= limit);
    let index = read_index(&temp)?;
    assert!(index.entries.contains_key(urls[0]), "刚访问的图片应保留");
    assert!(
        !index.entries.contains_key(urls[1]),
        "最久未访问的图片应被淘汰"
    );
    assert!(index.entries.contains_key(urls[2]));
    Ok(())
}

#[tokio::test]
async fn same_second_write_never_evicts_itself() -> Result<(), String> {
    let temp = TempDir::new("same-second")?;
    let file = png()?;
    let limit = file.len() as u64 * 2;
    let cache = ImageCache::open_with(&temp.root(), OriginPolicy::Production, Some(limit));
    let older = "https://upload-os-bbs.mihoyo.com/z.png";
    let newer = "https://upload-os-bbs.mihoyo.com/a.png";
    let _ = store_image(&cache, older, &file, 1_000).await;
    let outcome = store_image(&cache, newer, &file, 1_000).await;
    assert!(outcome.cached_path().is_some(), "同秒写入不应淘汰自身");
    assert!(read_index(&temp)?.entries.contains_key(newer));
    Ok(())
}

#[tokio::test]
async fn lowering_the_limit_evicts_until_the_cache_fits() -> Result<(), String> {
    let temp = TempDir::new("lower")?;
    let file = png()?;
    let limit = file.len() as u64 * 3;
    let cache = ImageCache::open_with(&temp.root(), OriginPolicy::Production, Some(limit));
    let urls = [
        "https://upload-os-bbs.mihoyo.com/a.png",
        "https://upload-os-bbs.mihoyo.com/b.png",
        "https://upload-os-bbs.mihoyo.com/c.png",
    ];
    for (index, url) in urls.iter().enumerate() {
        let _ = store_image(&cache, url, &file, 1_000 + index as u64).await;
    }
    cache.set_limit_bytes(file.len() as u64 * 2)?;
    assert!(cache.used_bytes() <= file.len() as u64 * 2);
    let index = read_index(&temp)?;
    assert!(!index.entries.contains_key(urls[0]));
    assert_eq!(index.entries.len(), 2);

    cache.set_limit(CacheLimit::Mb512)?;
    let reopened = cache_with(&temp, None);
    assert_eq!(reopened.limit(), CacheLimit::Mb512);
    Ok(())
}

#[tokio::test]
async fn clearing_removes_files_and_resets_usage_but_keeps_the_limit() -> Result<(), String> {
    let temp = TempDir::new("clear")?;
    let cache = cache_with(&temp, None);
    let file = png()?;
    for url in [
        "https://upload-os-bbs.mihoyo.com/a.png",
        "https://upload-os-bbs.mihoyo.com/b.png",
    ] {
        let _ = store_image(&cache, url, &file, 1_000).await;
    }
    cache.set_limit(CacheLimit::Mb1024)?;
    assert_ne!(cache.used_bytes(), 0);
    cache.clear()?;
    assert_eq!(cache.used_bytes(), 0);
    let objects = fs::read_dir(temp.objects_dir()).map_err(|error| error.to_string())?;
    assert_eq!(objects.count(), 0);
    let reopened = cache_with(&temp, None);
    assert_eq!(reopened.used_bytes(), 0);
    assert_eq!(reopened.limit(), CacheLimit::Mb1024);
    Ok(())
}

#[tokio::test]
async fn loopback_origin_serves_an_image_over_http() -> Result<(), String> {
    let temp = TempDir::new("loopback")?;
    let file = png()?;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|error| error.to_string())?;
    let address = listener.local_addr().map_err(|error| error.to_string())?;
    let payload = file.clone();
    let server = tokio::spawn(async move {
        let Ok((mut socket, _)) = listener.accept().await else {
            return;
        };
        let mut request = [0_u8; 2048];
        let _ = tokio::io::AsyncReadExt::read(&mut socket, &mut request).await;
        let header = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: image/png\r\nConnection: close\r\n\r\n",
            payload.len()
        );
        let _ = tokio::io::AsyncWriteExt::write_all(&mut socket, header.as_bytes()).await;
        let _ = tokio::io::AsyncWriteExt::write_all(&mut socket, &payload).await;
        let _ = tokio::io::AsyncWriteExt::shutdown(&mut socket).await;
    });
    let origin =
        TrustedOrigin::from_origin_str(&format!("http://{address}")).ok_or("回环源应可用")?;
    let cache = cache_with(&temp, Some(origin));
    let outcome = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        cache.load(&format!("http://{address}/image.png"), placeholder()),
    )
    .await
    .map_err(|error| error.to_string())?;
    server.await.map_err(|error| error.to_string())?;
    let path = outcome.cached_path().ok_or("回环图片应落盘")?;
    assert_eq!(fs::read(path).map_err(|error| error.to_string())?, file);
    Ok(())
}

#[tokio::test]
async fn loopback_origin_mirrors_trusted_official_urls_and_keeps_whitelist() -> Result<(), String> {
    let temp = TempDir::new("loopback-official")?;
    let file = png()?;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|error| error.to_string())?;
    let address = listener.local_addr().map_err(|error| error.to_string())?;
    let payload = file.clone();
    let requested = Arc::new(std::sync::Mutex::new(Vec::new()));
    let requested_by_server = requested.clone();
    let server = tokio::spawn(async move {
        let Ok((mut socket, _)) = listener.accept().await else {
            return;
        };
        let mut request = [0_u8; 2048];
        let read = tokio::io::AsyncReadExt::read(&mut socket, &mut request)
            .await
            .unwrap_or_default();
        let head = String::from_utf8_lossy(&request[..read]).into_owned();
        if let Some(path) = head.split_whitespace().nth(1)
            && let Ok(mut log) = requested_by_server.lock()
        {
            log.push(path.to_owned());
        }
        let header = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: image/png\r\nConnection: close\r\n\r\n",
            payload.len()
        );
        let _ = tokio::io::AsyncWriteExt::write_all(&mut socket, header.as_bytes()).await;
        let _ = tokio::io::AsyncWriteExt::write_all(&mut socket, &payload).await;
        let _ = tokio::io::AsyncWriteExt::shutdown(&mut socket).await;
    });
    let origin =
        TrustedOrigin::from_origin_str(&format!("http://{address}")).ok_or("回环源应可用")?;
    let cache = cache_with(&temp, Some(origin));
    let official =
        "https://upload-os-bbs.mihoyo.com/game_record/genshin/equip/UI_RelicIcon_14001_4.png";
    let outcome = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        cache.load(official, placeholder()),
    )
    .await
    .map_err(|error| error.to_string())?;
    server.await.map_err(|error| error.to_string())?;
    let path = outcome
        .cached_path()
        .ok_or("受信官方 URL 应经回环夹具真实落盘")?;
    assert_eq!(fs::read(path).map_err(|error| error.to_string())?, file);
    assert_eq!(
        requested
            .lock()
            .map_err(|_| "request log poisoned".to_owned())?
            .as_slice(),
        ["/game_record/genshin/equip/UI_RelicIcon_14001_4.png"],
        "回环模式只按路径镜像受信官方主机"
    );
    let cached = cache
        .cached_path_if_present(official)
        .ok_or("缓存键应保持原始官方 URL")?;
    assert!(cached.is_file());

    for rejected in [
        "https://example.com/game_record/genshin/equip/a.png",
        "http://upload-os-bbs.mihoyo.com/game_record/genshin/equip/a.png",
        "https://upload-os-bbs.mihoyo.com.evil.example/a.png",
    ] {
        let outcome = cache
            .load_with(rejected, placeholder(), 1_000, |_url| async {
                panic!("非受信主机不得请求回环夹具：{rejected}");
            })
            .await;
        assert!(outcome.is_placeholder(), "{rejected} should be rejected");
        assert_eq!(
            outcome.failure(),
            Some(ImageFailure::OriginRejected),
            "{rejected}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn cache_hits_batch_persistence_and_flush_on_drop() -> Result<(), String> {
    let temp = TempDir::new("hit-batch")?;
    let file = png()?;
    let url = "https://upload-os-bbs.mihoyo.com/batch.png";
    let cache = cache_with(&temp, None);
    let _ = store_image(&cache, url, &file, 1_000).await;
    assert_eq!(cache.inner.persist_writes.load(Ordering::SeqCst), 1);
    for offset in 0..4 {
        let hit = cache
            .load_with(url, placeholder(), 1_001 + offset, |_url| async {
                Err(HttpError::Response)
            })
            .await;
        assert!(hit.cached_path().is_some());
    }
    assert_eq!(
        cache.inner.persist_writes.load(Ordering::SeqCst),
        1,
        "four cache hits must not rewrite the full index"
    );
    assert_eq!(read_index(&temp)?.entries[url].last_accessed, 1_000);
    cache.flush()?;
    assert_eq!(cache.inner.persist_writes.load(Ordering::SeqCst), 2);
    assert_eq!(read_index(&temp)?.entries[url].last_accessed, 1_004);

    let _ = cache
        .load_with(url, placeholder(), 2_000, |_url| async {
            Err(HttpError::Response)
        })
        .await;
    drop(cache);
    assert_eq!(
        read_index(&temp)?.entries[url].last_accessed,
        2_000,
        "dropping the cache flushes pending access timestamps"
    );
    Ok(())
}

#[tokio::test]
async fn not_found_negative_cache_skips_refetch_until_ttl() -> Result<(), String> {
    let temp = TempDir::new("negative-404")?;
    let cache = cache_with(&temp, None);
    let file = png()?;
    let url = "https://upload-os-bbs.mihoyo.com/game_record/genshin/equip/missing.png";
    let calls = Arc::new(AtomicUsize::new(0));
    let calls_for_fetch = calls.clone();
    let first = cache
        .load_with(url, placeholder(), 1_000, move |_url| async move {
            calls_for_fetch.fetch_add(1, Ordering::SeqCst);
            Err(HttpError::Status(404))
        })
        .await;
    assert_eq!(first.failure(), Some(ImageFailure::HttpStatus(404)));
    assert_eq!(first.failure().map(ImageFailure::code), Some("not_found"));

    let second = cache
        .load_with(url, placeholder(), 1_100, |_url| async {
            panic!("negative cache should skip the second 404 request");
        })
        .await;
    assert_eq!(second.failure(), Some(ImageFailure::HttpStatus(404)));
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let calls_for_fetch = calls.clone();
    let recovered = cache
        .load_with(
            url,
            placeholder(),
            1_000 + NEGATIVE_TTL_NOT_FOUND_SECS + 1,
            move |_url| async move {
                calls_for_fetch.fetch_add(1, Ordering::SeqCst);
                Ok(file)
            },
        )
        .await;
    assert!(
        recovered.cached_path().is_some(),
        "TTL 过期后应重新请求并恢复"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    Ok(())
}

#[tokio::test]
async fn decode_and_network_failures_use_short_negative_cache() -> Result<(), String> {
    let temp = TempDir::new("negative-failure")?;
    let cache = cache_with(&temp, None);
    let file = png()?;
    let decode_url = "https://upload-os-bbs.mihoyo.com/decode.png";
    let calls = Arc::new(AtomicUsize::new(0));
    let calls_for_fetch = calls.clone();
    let bad = cache
        .load_with(decode_url, placeholder(), 1_000, move |_url| async move {
            calls_for_fetch.fetch_add(1, Ordering::SeqCst);
            Ok(b"<html>not an image</html>".to_vec())
        })
        .await;
    assert_eq!(bad.failure(), Some(ImageFailure::Decode));
    let skipped = cache
        .load_with(decode_url, placeholder(), 1_050, |_url| async {
            panic!("decode failure should be negatively cached");
        })
        .await;
    assert_eq!(skipped.failure(), Some(ImageFailure::Decode));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let calls_for_fetch = calls.clone();
    let recovered = cache
        .load_with(
            decode_url,
            placeholder(),
            1_000 + NEGATIVE_TTL_DECODE_SECS + 1,
            move |_url| async move {
                calls_for_fetch.fetch_add(1, Ordering::SeqCst);
                Ok(file)
            },
        )
        .await;
    assert!(recovered.cached_path().is_some());
    assert_eq!(calls.load(Ordering::SeqCst), 2);

    let offline_url = "https://upload-os-bbs.mihoyo.com/offline-cache.png";
    let offline_calls = Arc::new(AtomicUsize::new(0));
    let offline_for_fetch = offline_calls.clone();
    let offline = cache
        .load_with(offline_url, placeholder(), 2_000, move |_url| async move {
            offline_for_fetch.fetch_add(1, Ordering::SeqCst);
            Err(HttpError::Connect)
        })
        .await;
    assert_eq!(offline.failure(), Some(ImageFailure::Offline));
    let skipped = cache
        .load_with(offline_url, placeholder(), 2_010, |_url| async {
            panic!("network failure should be negatively cached briefly");
        })
        .await;
    assert_eq!(skipped.failure(), Some(ImageFailure::Offline));
    assert_eq!(offline_calls.load(Ordering::SeqCst), 1);
    let offline_for_fetch = offline_calls.clone();
    let _ = cache
        .load_with(
            offline_url,
            placeholder(),
            2_000 + NEGATIVE_TTL_NETWORK_SECS + 1,
            move |_url| async move {
                offline_for_fetch.fetch_add(1, Ordering::SeqCst);
                Err(HttpError::Connect)
            },
        )
        .await;
    assert_eq!(offline_calls.load(Ordering::SeqCst), 2);
    Ok(())
}

#[tokio::test]
async fn concurrent_fetches_are_bounded_by_the_semaphore() -> Result<(), String> {
    let temp = TempDir::new("bounded")?;
    let cache = cache_with(&temp, None);
    let file = png()?;
    let active = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let urls: Vec<String> = (0..(MAX_CONCURRENT_FETCHES * 2))
        .map(|index| format!("https://upload-os-bbs.mihoyo.com/limit-{index}.png"))
        .collect();
    let futures = urls.iter().map(|url| {
        let active = active.clone();
        let peak = peak.clone();
        let file = file.clone();
        cache.load_with(url.as_str(), placeholder(), 1_000, move |_url| async move {
            let current = active.fetch_add(1, Ordering::SeqCst) + 1;
            peak.fetch_max(current, Ordering::SeqCst);
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
            active.fetch_sub(1, Ordering::SeqCst);
            Ok(file)
        })
    });
    let outcomes = futures_util::future::join_all(futures).await;
    assert!(
        outcomes
            .iter()
            .all(|outcome| outcome.cached_path().is_some())
    );
    let peak = peak.load(Ordering::SeqCst);
    assert!(
        peak <= MAX_CONCURRENT_FETCHES,
        "concurrent fetch peak {peak} exceeded limit {MAX_CONCURRENT_FETCHES}"
    );
    assert!(
        peak > 1,
        "test must exercise more than one concurrent fetch"
    );
    Ok(())
}

#[tokio::test]
async fn shared_http_client_reuses_one_keep_alive_connection() -> Result<(), String> {
    let temp = TempDir::new("shared-client")?;
    let file = png()?;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|error| error.to_string())?;
    let address = listener.local_addr().map_err(|error| error.to_string())?;
    let payload = file.clone();
    let connections = Arc::new(AtomicUsize::new(0));
    let connections_for_server = connections.clone();
    let server = tokio::spawn(async move {
        let Ok((mut socket, _)) = listener.accept().await else {
            return;
        };
        connections_for_server.fetch_add(1, Ordering::SeqCst);
        for _ in 0..2 {
            let mut request = Vec::new();
            let mut chunk = [0_u8; 1024];
            loop {
                let read = match tokio::io::AsyncReadExt::read(&mut socket, &mut chunk).await {
                    Ok(0) | Err(_) => return,
                    Ok(read) => read,
                };
                request.extend_from_slice(&chunk[..read]);
                if request.windows(4).any(|window| window == b"\r\n\r\n") {
                    break;
                }
            }
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: image/png\r\n\r\n",
                payload.len()
            );
            if tokio::io::AsyncWriteExt::write_all(&mut socket, header.as_bytes())
                .await
                .is_err()
            {
                return;
            }
            if tokio::io::AsyncWriteExt::write_all(&mut socket, &payload)
                .await
                .is_err()
            {
                return;
            }
            let _ = tokio::io::AsyncWriteExt::flush(&mut socket).await;
        }
        let _ = tokio::io::AsyncWriteExt::shutdown(&mut socket).await;
    });
    let origin =
        TrustedOrigin::from_origin_str(&format!("http://{address}")).ok_or("回环源应可用")?;
    let cache = cache_with(&temp, Some(origin));
    for path in ["/a.png", "/b.png"] {
        let outcome = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            cache.load(&format!("http://{address}{path}"), placeholder()),
        )
        .await
        .map_err(|error| error.to_string())?;
        assert!(outcome.cached_path().is_some(), "{path} 应加载成功");
    }
    tokio::time::timeout(std::time::Duration::from_secs(5), server)
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())?;
    assert_eq!(
        connections.load(Ordering::SeqCst),
        1,
        "两次请求应复用共享客户端的一条连接"
    );
    Ok(())
}

#[tokio::test]
async fn proxy_failure_falls_back_to_direct_loopback_image_fetch() -> Result<(), String> {
    let temp = TempDir::new("proxy-fallback")?;
    let file = png()?;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|error| error.to_string())?;
    let address = listener.local_addr().map_err(|error| error.to_string())?;
    let payload = file.clone();
    let server = tokio::spawn(async move {
        let Ok((mut socket, _)) = listener.accept().await else {
            return;
        };
        let mut request = [0_u8; 2048];
        let _ = tokio::io::AsyncReadExt::read(&mut socket, &mut request).await;
        let header = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: image/png\r\nConnection: close\r\n\r\n",
            payload.len()
        );
        let _ = tokio::io::AsyncWriteExt::write_all(&mut socket, header.as_bytes()).await;
        let _ = tokio::io::AsyncWriteExt::write_all(&mut socket, &payload).await;
        let _ = tokio::io::AsyncWriteExt::shutdown(&mut socket).await;
    });
    let dead_proxy = {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .map_err(|error| error.to_string())?;
        listener.local_addr().map_err(|error| error.to_string())?
    };
    let http = Client::new(HttpConfig {
        proxy: Some(format!("http://{dead_proxy}")),
        proxy_fallback: true,
        connect_timeout: std::time::Duration::from_secs(2),
        timeout: Some(std::time::Duration::from_secs(3)),
        ..HttpConfig::default()
    });
    let origin =
        TrustedOrigin::from_origin_str(&format!("http://{address}")).ok_or("回环源应可用")?;
    let cache =
        ImageCache::open_with_client(&temp.root(), OriginPolicy::Loopback(origin), None, http);
    let outcome = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        cache.load(&format!("http://{address}/direct.png"), placeholder()),
    )
    .await
    .map_err(|error| error.to_string())?;
    server.await.map_err(|error| error.to_string())?;
    let path = outcome.cached_path().ok_or("代理失败后应回退直连并缓存")?;
    assert_eq!(fs::read(path).map_err(|error| error.to_string())?, file);
    Ok(())
}

#[tokio::test]
#[ignore = "需要访问官方图片 CDN（真实网络探针）"]
async fn live_probe_official_avatar_through_default_network_path() -> Result<(), String> {
    let temp = TempDir::new("live-probe")?;
    let cache = ImageCache::open_with(&temp.root(), OriginPolicy::Production, None);
    let url = "https://upload-os-bbs.mihoyo.com/game_record/genshin/character_icon/UI_AvatarIcon_Ayaka.png";
    let outcome = tokio::time::timeout(
        std::time::Duration::from_secs(30),
        cache.load(url, placeholder()),
    )
    .await
    .map_err(|error| error.to_string())?;
    let path = outcome
        .cached_path()
        .ok_or_else(|| format!("live probe failed: {:?}", outcome.failure()))?;
    assert!(fs::metadata(path).is_ok_and(|metadata| metadata.len() > 1_000));
    Ok(())
}
