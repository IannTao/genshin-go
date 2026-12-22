//! Tests for manifest validation, scheduling, loopback transfers, and state.

use super::*;
use std::{error::Error, fmt::Write as _, future::Future, sync::atomic::AtomicUsize};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
    sync::Mutex as AsyncMutex,
};

/// Serializes tests that read or write process environment variables.
static ENV_LOCK: AsyncMutex<()> = AsyncMutex::const_new(());

struct EnvGuard {
    saved: Vec<(String, Option<String>)>,
}

impl EnvGuard {
    fn new() -> Self {
        Self { saved: Vec::new() }
    }

    fn set(&mut self, key: &str, value: Option<&str>) {
        if !self.saved.iter().any(|(saved, _)| saved == key) {
            self.saved.push((key.to_owned(), std::env::var(key).ok()));
        }
        write_env(key, value);
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        for (key, value) in &self.saved {
            write_env(key, value.as_deref());
        }
    }
}

#[expect(
    unsafe_code,
    reason = "tests set process environment variables to drive fixture sequences"
)]
fn write_env(key: &str, value: Option<&str>) {
    unsafe {
        match value {
            Some(value) => std::env::set_var(key, value),
            None => std::env::remove_var(key),
        }
    }
}

fn sandbox(name: &str) -> Result<PathBuf, Box<dyn Error>> {
    let unique = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/t01-fixtures")
        .join(format!("app-update-{name}-{}-{unique}", std::process::id()));
    fs::create_dir_all(&path)?;
    Ok(path)
}

fn manifest_json(version: &str, channel: &str, asset_url: &str, sha: &str, size: u64) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({
        "schema": 1,
        "id": DEFAULT_APP_ID,
        "version": version,
        "channel": channel,
        "published_at": "2026-12-12T00:00:00Z",
        "notes": "测试更新说明",
        "assets": {
            "windows-x86_64": {
                "url": asset_url,
                "sha256": sha,
                "size": size,
            }
        }
    }))
    .unwrap_or_default()
}

fn benign_manifest() -> serde_json::Value {
    serde_json::json!({
        "schema": 1,
        "id": DEFAULT_APP_ID,
        "version": "1.0.1",
        "channel": "stable",
        "notes": "测试说明",
        "assets": {
            "windows-x86_64": {
                "url": "app.zip",
                "sha256": "a".repeat(64),
                "size": 128,
            }
        }
    })
}

fn parse_value(value: &serde_json::Value, allow_loopback: bool) -> Result<Manifest, String> {
    parse_manifest(
        &value.to_string(),
        DEFAULT_APP_ID,
        UpdateChannel::Stable,
        STABLE_MANIFEST_URL,
        allow_loopback,
    )
}

fn service(root: &Path, base: &str) -> Result<AppUpdateService, Box<dyn Error>> {
    Ok(AppUpdateService::for_tests(
        root,
        "1.0.0",
        &format!("{base}/latest.json"),
    )?)
}

fn len_u64(bytes: &[u8]) -> u64 {
    u64::try_from(bytes.len()).unwrap_or_default()
}

struct TestServer {
    base: String,
    handle: tokio::task::JoinHandle<()>,
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

struct Request {
    path: String,
    target: String,
    range: Option<u64>,
}

enum Reply {
    Response {
        status: u16,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    },
    Partial {
        headers: Vec<(String, String)>,
        body: Vec<u8>,
        keep: usize,
    },
    Stream {
        headers: Vec<(String, String)>,
        chunks: Vec<Vec<u8>>,
        delay: Duration,
    },
}

impl Reply {
    fn ok(body: Vec<u8>) -> Self {
        Self::Response {
            status: 200,
            headers: Vec::new(),
            body,
        }
    }

    fn status(status: u16, body: Vec<u8>) -> Self {
        Self::Response {
            status,
            headers: Vec::new(),
            body,
        }
    }
}

async fn start_server<F, Fut>(handler: F) -> Result<TestServer, Box<dyn Error>>
where
    F: Fn(Request) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Reply> + Send + 'static,
{
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let address = listener.local_addr()?;
    let handler = std::sync::Arc::new(handler);
    let handle = tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let handler = handler.clone();
            tokio::spawn(async move {
                let Some(request) = read_request(&mut socket).await else {
                    return;
                };
                let reply = handler(request).await;
                let _ = write_reply(&mut socket, reply).await;
            });
        }
    });
    Ok(TestServer {
        base: format!("http://{address}"),
        handle,
    })
}

async fn read_request(socket: &mut TcpStream) -> Option<Request> {
    let mut buffer = Vec::new();
    let mut chunk = [0_u8; 1024];
    loop {
        let read = socket.read(&mut chunk).await.ok()?;
        if read == 0 {
            return None;
        }
        buffer.extend_from_slice(&chunk[..read]);
        if buffer.windows(4).any(|window| window == b"\r\n\r\n") {
            break;
        }
    }
    let text = String::from_utf8_lossy(&buffer);
    let mut lines = text.lines();
    let target = lines.next()?.split_whitespace().nth(1)?.to_owned();
    let path = target.split('?').next()?.to_owned();
    let range = lines.find_map(|line| {
        let lower = line.to_ascii_lowercase();
        let rest = lower.strip_prefix("range:")?.trim();
        let value = rest.strip_prefix("bytes=")?;
        value.split('-').next()?.parse::<u64>().ok()
    });
    Some(Request {
        path,
        target,
        range,
    })
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        206 => "Partial Content",
        400 => "Bad Request",
        404 => "Not Found",
        416 => "Range Not Satisfiable",
        500 => "Internal Server Error",
        _ => "Response",
    }
}

async fn write_reply(socket: &mut TcpStream, reply: Reply) -> Result<(), std::io::Error> {
    match reply {
        Reply::Response {
            status,
            headers,
            body,
        } => {
            let mut head = status_head(status, &headers, body.len());
            head.push_str("\r\n");
            socket.write_all(head.as_bytes()).await?;
            socket.write_all(&body).await?;
        }
        Reply::Partial {
            headers,
            body,
            keep,
        } => {
            let mut head = status_head(200, &headers, body.len());
            head.push_str("\r\n");
            socket.write_all(head.as_bytes()).await?;
            socket.write_all(&body[..keep.min(body.len())]).await?;
            socket.shutdown().await?;
        }
        Reply::Stream {
            headers,
            chunks,
            delay,
        } => {
            let total = chunks.iter().map(Vec::len).sum();
            let mut head = status_head(200, &headers, total);
            head.push_str("\r\n");
            socket.write_all(head.as_bytes()).await?;
            for chunk in chunks {
                tokio::time::sleep(delay).await;
                if socket.write_all(&chunk).await.is_err() {
                    return Ok(());
                }
                let _ = socket.flush().await;
            }
        }
    }
    Ok(())
}

fn status_head(status: u16, headers: &[(String, String)], length: usize) -> String {
    let mut head = format!("HTTP/1.1 {status} {}\r\n", reason(status));
    let mut has_length = false;
    for (name, value) in headers {
        if name.eq_ignore_ascii_case("content-length") {
            has_length = true;
        }
        let _ = write!(head, "{name}: {value}\r\n");
    }
    if !has_length {
        let _ = write!(head, "Content-Length: {length}\r\n");
    }
    head.push_str("Connection: close\r\n");
    head
}

#[test]
fn manifest_parsing_accepts_a_valid_document() -> Result<(), Box<dyn Error>> {
    let manifest = parse_value(&benign_manifest(), false)?;
    assert_eq!(manifest.version, Version::new(1, 0, 1));
    assert_eq!(manifest.asset.size, 128);
    assert_eq!(manifest.asset.sha256, "a".repeat(64));
    assert_eq!(manifest.asset.url.scheme(), "https");
    assert_eq!(manifest.notes.as_deref(), Some("测试说明"));
    Ok(())
}

type ManifestMutation = Box<dyn Fn(&mut serde_json::Value)>;

fn assert_manifest_rejected(cases: Vec<(&str, ManifestMutation)>) {
    for (name, change) in cases {
        let mut value = benign_manifest();
        change(&mut value);
        assert!(
            parse_value(&value, false).is_err(),
            "清单应当被拒绝：{name}"
        );
    }
}

#[test]
fn manifest_parsing_rejects_invalid_identity() {
    assert_manifest_rejected(vec![
        (
            "缺 schema",
            Box::new(|value| {
                value.as_object_mut().map(|object| object.remove("schema"));
            }),
        ),
        (
            "坏 schema",
            Box::new(|value| {
                value["schema"] = serde_json::json!(2);
            }),
        ),
        (
            "缺 id",
            Box::new(|value| {
                value.as_object_mut().map(|object| object.remove("id"));
            }),
        ),
        (
            "id 不符",
            Box::new(|value| {
                value["id"] = serde_json::json!("com.example.other");
            }),
        ),
        (
            "缺 version",
            Box::new(|value| {
                value.as_object_mut().map(|object| object.remove("version"));
            }),
        ),
        (
            "版本非法",
            Box::new(|value| {
                value["version"] = serde_json::json!("1.0");
            }),
        ),
        (
            "缺 channel",
            Box::new(|value| {
                value.as_object_mut().map(|object| object.remove("channel"));
            }),
        ),
        (
            "未知通道",
            Box::new(|value| {
                value["channel"] = serde_json::json!("nightly");
            }),
        ),
        (
            "通道不符",
            Box::new(|value| {
                value["channel"] = serde_json::json!("beta");
            }),
        ),
    ]);
}

#[test]
fn manifest_parsing_rejects_invalid_assets() {
    assert_manifest_rejected(vec![
        (
            "缺资产",
            Box::new(|value| {
                value.as_object_mut().map(|object| object.remove("assets"));
            }),
        ),
        (
            "缺 Windows 资产",
            Box::new(|value| {
                value["assets"] = serde_json::json!({ "macos-aarch64": { "url": "a.zip", "sha256": "a".repeat(64), "size": 1 } });
            }),
        ),
        (
            "缺资产地址",
            Box::new(|value| {
                value["assets"]["windows-x86_64"]
                    .as_object_mut()
                    .map(|object| object.remove("url"));
            }),
        ),
        (
            "空资产地址",
            Box::new(|value| {
                value["assets"]["windows-x86_64"]["url"] = serde_json::json!("  ");
            }),
        ),
        (
            "缺 sha",
            Box::new(|value| {
                value["assets"]["windows-x86_64"]
                    .as_object_mut()
                    .map(|object| object.remove("sha256"));
            }),
        ),
        (
            "缺大小",
            Box::new(|value| {
                value["assets"]["windows-x86_64"]
                    .as_object_mut()
                    .map(|object| object.remove("size"));
            }),
        ),
        (
            "坏 sha",
            Box::new(|value| {
                value["assets"]["windows-x86_64"]["sha256"] = serde_json::json!("a".repeat(63));
            }),
        ),
        (
            "非十六进制 sha",
            Box::new(|value| {
                value["assets"]["windows-x86_64"]["sha256"] = serde_json::json!("g".repeat(64));
            }),
        ),
        (
            "零大小",
            Box::new(|value| {
                value["assets"]["windows-x86_64"]["size"] = serde_json::json!(0);
            }),
        ),
        (
            "超大",
            Box::new(|value| {
                value["assets"]["windows-x86_64"]["size"] =
                    serde_json::json!(MAX_ARCHIVE_BYTES + 1);
            }),
        ),
        (
            "非 HTTPS",
            Box::new(|value| {
                value["assets"]["windows-x86_64"]["url"] =
                    serde_json::json!("http://example.com/app.zip");
            }),
        ),
    ]);
}

#[test]
fn loopback_http_is_allowed_only_for_tests() {
    let mut value = benign_manifest();
    value["assets"]["windows-x86_64"]["url"] = serde_json::json!("http://127.0.0.1:1234/app.zip");
    assert!(parse_value(&value, true).is_ok());
    assert!(parse_value(&value, false).is_err());
}

#[test]
fn production_assets_must_stay_on_the_manifest_origin() {
    let mut value = benign_manifest();
    value["assets"]["windows-x86_64"]["url"] =
        serde_json::json!("https://third-party.example/app.zip");
    assert!(
        parse_value(&value, false).is_err(),
        "跨源 HTTPS 资产应被拒绝"
    );
    assert!(parse_value(&value, true).is_ok(), "回环夹具不受同源限制");
}

#[test]
fn manifest_parsing_accepts_unified_date_versions() -> Result<(), Box<dyn Error>> {
    for (channel, version) in [
        (UpdateChannel::Stable, "1.1.0-20261223"),
        (UpdateChannel::Stable, "1.1.0-20261223.2"),
        (UpdateChannel::Beta, "1.1.0-20261223.1"),
    ] {
        let mut value = benign_manifest();
        let channel_name = match channel {
            UpdateChannel::Stable => "stable",
            UpdateChannel::Beta => "beta",
        };
        value["channel"] = serde_json::json!(channel_name);
        value["version"] = serde_json::json!(version);
        let manifest_url = match channel {
            UpdateChannel::Stable => STABLE_MANIFEST_URL,
            UpdateChannel::Beta => BETA_MANIFEST_URL,
        };
        let parsed = parse_manifest(
            &value.to_string(),
            DEFAULT_APP_ID,
            channel,
            manifest_url,
            false,
        )?;
        assert_eq!(parsed.version, Version::parse(version)?);
        assert_eq!(parsed.version.to_string(), version);
    }
    Ok(())
}

#[test]
fn beta_channel_manifest_is_bound_to_the_beta_channel() -> Result<(), Box<dyn Error>> {
    let mut value = benign_manifest();
    value["channel"] = serde_json::json!("beta");
    let parsed = parse_manifest(
        &value.to_string(),
        DEFAULT_APP_ID,
        UpdateChannel::Beta,
        BETA_MANIFEST_URL,
        false,
    )?;
    assert_eq!(parsed.version, Version::new(1, 0, 1));
    assert!(
        parse_value(&value, false).is_err(),
        "稳定通道不得读取 beta 清单"
    );
    Ok(())
}

#[test]
fn semver_comparison_handles_prereleases() -> Result<(), Box<dyn Error>> {
    fn newer(candidate: &str, current: &str) -> Result<bool, semver::Error> {
        Ok(Version::parse(candidate)? > Version::parse(current)?)
    }
    assert!(newer("1.0.1-beta.1", "1.0.0")?);
    assert!(newer("1.1.0", "1.0.9")?);
    assert!(!newer("1.0.0", "1.0.0")?);
    assert!(!newer("1.0.0", "1.0.1-beta.1")?);
    assert!(newer("1.0.0-beta.2", "1.0.0-beta.1")?);
    assert!(!newer("1.0.0-beta.1", "1.0.0")?);
    Ok(())
}

#[test]
fn unified_date_versions_order_strictly_across_legacy_and_beta() -> Result<(), Box<dyn Error>> {
    let chain = [
        "1.0.6",
        "1.0.7-beta.20261222.1",
        "1.1.0-20261223",
        "1.1.0-20261223.1",
        "1.1.0-20261223.2",
        "1.1.0-20261224",
    ];
    for pair in chain.windows(2) {
        let older = Version::parse(pair[0])?;
        let newer = Version::parse(pair[1])?;
        assert!(newer > older, "期望 {} > {}", pair[1], pair[0]);
        assert!(older < newer, "期望 {} < {}", pair[0], pair[1]);
    }
    assert_eq!(
        Version::parse("1.1.0-20261223")?.to_string(),
        "1.1.0-20261223"
    );
    assert_eq!(
        Version::parse("1.1.0-20261223.1")?.to_string(),
        "1.1.0-20261223.1"
    );
    Ok(())
}

#[tokio::test]
async fn legacy_clients_recognize_and_upgrade_to_unified_date_versions()
-> Result<(), Box<dyn Error>> {
    let _env = ENV_LOCK.lock().await;
    let asset = b"unified date archive".to_vec();
    let sha = sha256_hex(&asset);
    let cases = [
        ("1.0.6", "1.1.0-20261223", UpdateChannel::Stable, "stable"),
        (
            "1.0.7-beta.20261222.1",
            "1.1.0-20261223",
            UpdateChannel::Stable,
            "stable",
        ),
        ("1.0.6", "1.1.0-20261223.1", UpdateChannel::Beta, "beta"),
        (
            "1.0.7-beta.20261222.1",
            "1.1.0-20261223.1",
            UpdateChannel::Beta,
            "beta",
        ),
    ];
    for (index, (current, target, channel, channel_name)) in cases.into_iter().enumerate() {
        let root = sandbox(&format!("unified-upgrade-{index}"))?;
        let manifest = manifest_json(target, channel_name, "asset.zip", &sha, len_u64(&asset));
        let handler = {
            let manifest = manifest.clone();
            let asset = asset.clone();
            move |request: Request| {
                let manifest = manifest.clone();
                let asset = asset.clone();
                async move {
                    match request.path.as_str() {
                        "/latest.json" => Reply::ok(manifest),
                        "/asset.zip" => Reply::ok(asset),
                        _ => Reply::status(404, Vec::new()),
                    }
                }
            }
        };
        let server = start_server(handler).await?;
        let service =
            AppUpdateService::for_tests(&root, current, &format!("{}/latest.json", server.base))?;
        assert_eq!(
            service.check_now(channel).await?,
            CheckOutcome::Ready,
            "{current} 应识别并升级到 {target}"
        );
        let state = service.state();
        assert_eq!(state.phase, UpdatePhase::Ready, "{current} -> {target}");
        assert_eq!(state.channel, Some(channel));
        assert_eq!(state.version.as_deref(), Some(target));
        assert_eq!(state.version_relation, VersionRelation::Newer);
        assert_eq!(state.downloaded_version.as_deref(), Some(target));
        let archive = root.join("updates").join(format!("{target}.zip"));
        assert!(archive.is_file(), "应当下载 {target} 更新包");
        assert_eq!(fs::read(archive)?, asset);
    }
    Ok(())
}

#[tokio::test]
async fn stable_channel_accepts_unified_date_current_and_target_versions()
-> Result<(), Box<dyn Error>> {
    let _env = ENV_LOCK.lock().await;
    let asset = b"stable date archive".to_vec();
    let sha = sha256_hex(&asset);

    let root = sandbox("stable-date-newer")?;
    let manifest = manifest_json(
        "1.1.0-20261223.2",
        "stable",
        "asset.zip",
        &sha,
        len_u64(&asset),
    );
    let handler = {
        let manifest = manifest.clone();
        let asset = asset.clone();
        move |request: Request| {
            let manifest = manifest.clone();
            let asset = asset.clone();
            async move {
                match request.path.as_str() {
                    "/latest.json" => Reply::ok(manifest),
                    "/asset.zip" => Reply::ok(asset),
                    _ => Reply::status(404, Vec::new()),
                }
            }
        }
    };
    let server = start_server(handler).await?;
    let service = AppUpdateService::for_tests(
        &root,
        "1.1.0-20261223",
        &format!("{}/latest.json", server.base),
    )?;
    assert_eq!(
        service.check_now(UpdateChannel::Stable).await?,
        CheckOutcome::Ready
    );
    assert_eq!(
        service.state().downloaded_version.as_deref(),
        Some("1.1.0-20261223.2")
    );

    let root = sandbox("stable-date-older")?;
    let asset_requests = std::sync::Arc::new(AtomicUsize::new(0));
    let manifest = manifest_json(
        "1.1.0-20261223",
        "stable",
        "asset.zip",
        &sha,
        len_u64(&asset),
    );
    let handler = {
        let asset_requests = asset_requests.clone();
        move |request: Request| {
            let asset_requests = asset_requests.clone();
            let manifest = manifest.clone();
            async move {
                if request.path == "/latest.json" {
                    Reply::ok(manifest)
                } else {
                    asset_requests.fetch_add(1, Ordering::SeqCst);
                    Reply::status(404, Vec::new())
                }
            }
        }
    };
    let server = start_server(handler).await?;
    let service = AppUpdateService::for_tests(
        &root,
        "1.1.0-20261223.2",
        &format!("{}/latest.json", server.base),
    )?;
    assert_eq!(
        service.check_now(UpdateChannel::Stable).await?,
        CheckOutcome::UpToDate
    );
    let state = service.state();
    assert_eq!(state.version_relation, VersionRelation::Older);
    assert_eq!(state.version.as_deref(), Some("1.1.0-20261223"));
    assert_eq!(asset_requests.load(Ordering::SeqCst), 0);
    Ok(())
}

#[test]
fn backoff_grows_to_the_24_hour_cap() {
    assert_eq!(backoff_secs(0), 6 * 60 * 60);
    assert_eq!(backoff_secs(1), 6 * 60 * 60);
    assert_eq!(backoff_secs(2), 12 * 60 * 60);
    assert_eq!(backoff_secs(3), 24 * 60 * 60);
    assert_eq!(backoff_secs(99), 24 * 60 * 60);
}

#[test]
fn startup_delay_stays_between_ten_and_fifteen_seconds() {
    assert!(STARTUP_DELAY >= Duration::from_secs(10));
    assert!(STARTUP_DELAY <= Duration::from_secs(15));
}

#[test]
fn channel_selects_a_fixed_manifest_url() -> Result<(), Box<dyn Error>> {
    let config = AppUpdateConfig {
        app_id: DEFAULT_APP_ID.to_owned(),
        current_version: Version::new(1, 0, 0),
        manifest_override: None,
        allow_loopback_http: false,
    };
    assert_eq!(
        config.manifest_url(UpdateChannel::Stable),
        STABLE_MANIFEST_URL
    );
    assert_eq!(config.manifest_url(UpdateChannel::Beta), BETA_MANIFEST_URL);
    let overridden = AppUpdateConfig::for_tests("1.0.0", "http://127.0.0.1:9/latest.json")?;
    assert_eq!(
        overridden.manifest_url(UpdateChannel::Beta),
        "http://127.0.0.1:9/latest.json?channel=beta"
    );
    assert_eq!(
        overridden.manifest_url(UpdateChannel::Stable),
        "http://127.0.0.1:9/latest.json?channel=stable"
    );
    Ok(())
}

#[tokio::test]
async fn loopback_check_downloads_and_persists_ready() -> Result<(), Box<dyn Error>> {
    let _env = ENV_LOCK.lock().await;
    let root = sandbox("ready")?;
    let asset = b"fake archive bytes for the ready test".to_vec();
    let sha = sha256_hex(&asset);
    let manifest = manifest_json("1.0.1", "stable", "asset.zip", &sha, len_u64(&asset));
    let handler = {
        let asset = asset.clone();
        let manifest = manifest.clone();
        move |request: Request| {
            let asset = asset.clone();
            let manifest = manifest.clone();
            async move {
                match request.path.as_str() {
                    "/latest.json" => Reply::ok(manifest),
                    "/asset.zip" => Reply::ok(asset),
                    _ => Reply::status(404, Vec::new()),
                }
            }
        }
    };
    let server = start_server(handler).await?;
    let service = service(&root, &server.base)?;

    assert_eq!(
        service.check_now(UpdateChannel::Stable).await?,
        CheckOutcome::Ready
    );
    let state = service.state();
    assert_eq!(state.phase, UpdatePhase::Ready);
    assert_eq!(state.downloaded_version.as_deref(), Some("1.0.1"));
    assert_eq!(state.notes.as_deref(), Some("测试更新说明"));
    let archive = root.join("updates").join("1.0.1.zip");
    assert_eq!(fs::read(&archive)?, asset);
    assert!(!root.join("updates").join("1.0.1.zip.part").exists());
    assert!(state.last_check_at.is_some());
    assert!(
        state
            .next_check_at
            .is_some_and(|next| next > state.last_check_at.unwrap_or_default())
    );
    assert!(root.join("updates/state.json").is_file());
    let persisted: UpdateState =
        serde_json::from_slice(&fs::read(root.join("updates/state.json"))?)?;
    assert_eq!(persisted.downloaded_version.as_deref(), Some("1.0.1"));
    assert_eq!(persisted.downloaded_path, state.downloaded_path);
    assert_eq!(persisted.sha256.as_deref(), Some(sha.as_str()));
    assert_eq!(persisted.downloaded_bytes, len_u64(&asset));
    assert_eq!(persisted.notes.as_deref(), Some("测试更新说明"));
    assert_eq!(persisted.last_check_at, state.last_check_at);
    Ok(())
}

#[tokio::test]
async fn loopback_up_to_date_does_not_download() -> Result<(), Box<dyn Error>> {
    let _env = ENV_LOCK.lock().await;
    let root = sandbox("up-to-date")?;
    let requested = std::sync::Arc::new(AtomicUsize::new(0));
    let manifest = manifest_json("1.0.0", "stable", "asset.zip", &"a".repeat(64), 10);
    let handler = {
        let requested = requested.clone();
        move |request: Request| {
            let requested = requested.clone();
            let manifest = manifest.clone();
            async move {
                requested.fetch_add(1, Ordering::SeqCst);
                match request.path.as_str() {
                    "/latest.json" => Reply::ok(manifest),
                    _ => Reply::status(404, Vec::new()),
                }
            }
        }
    };
    let server = start_server(handler).await?;
    let service = service(&root, &server.base)?;
    assert_eq!(
        service.check_now(UpdateChannel::Stable).await?,
        CheckOutcome::UpToDate
    );
    assert_eq!(requested.load(Ordering::SeqCst), 1);
    assert_eq!(service.state().phase, UpdatePhase::UpToDate);
    Ok(())
}

#[tokio::test]
async fn loopback_errors_fail_silently_and_schedule_backoff() -> Result<(), Box<dyn Error>> {
    let _env = ENV_LOCK.lock().await;
    let root = sandbox("errors")?;
    for status in [404_u16, 500] {
        let handler = move |_request: Request| async move { Reply::status(status, Vec::new()) };
        let server = start_server(handler).await?;
        let service = service(&root, &server.base)?;
        service.set_state(UpdateState::default());
        assert!(service.check_now(UpdateChannel::Stable).await.is_err());
        let state = service.state();
        assert_eq!(state.phase, UpdatePhase::Failed);
        assert_eq!(state.failure_count, 1);
        let next = state.next_check_at.ok_or("失败后应写入 next_check_at")?;
        let now = unix_now();
        assert!(next >= now + 6 * 60 * 60 - 5);
        assert!(next <= now + 6 * 60 * 60 + 60);
    }
    Ok(())
}

#[tokio::test]
async fn rejected_manifests_never_request_the_asset() -> Result<(), Box<dyn Error>> {
    let _env = ENV_LOCK.lock().await;
    let root = sandbox("reject-manifests")?;
    let asset_requests = std::sync::Arc::new(AtomicUsize::new(0));
    let body = std::sync::Arc::new(Mutex::new(Vec::new()));
    let handler = {
        let asset_requests = asset_requests.clone();
        let body = body.clone();
        move |request: Request| {
            let asset_requests = asset_requests.clone();
            let body = body.clone();
            async move {
                match request.path.as_str() {
                    "/latest.json" => Reply::ok(
                        body.lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .clone(),
                    ),
                    "/asset.zip" => {
                        asset_requests.fetch_add(1, Ordering::SeqCst);
                        Reply::ok(b"asset that must not be fetched".to_vec())
                    }
                    _ => Reply::status(404, Vec::new()),
                }
            }
        }
    };
    let server = start_server(handler).await?;
    let service = service(&root, &server.base)?;
    let mut wrong_channel = benign_manifest();
    wrong_channel["channel"] = serde_json::json!("beta");
    let cases = [
        ("损坏 JSON", br#"{"schema":1,"broken":"#.to_vec()),
        (
            "缺字段",
            serde_json::to_vec(&serde_json::json!({
                "schema": 1,
                "id": DEFAULT_APP_ID,
            }))
            .unwrap_or_default(),
        ),
        (
            "通道不符",
            serde_json::to_vec(&wrong_channel).unwrap_or_default(),
        ),
        (
            "schema 不受支持",
            serde_json::to_vec(&serde_json::json!({
                "schema": 2,
                "id": DEFAULT_APP_ID,
                "version": "1.0.1",
                "channel": "stable",
            }))
            .unwrap_or_default(),
        ),
    ];
    for (name, bytes) in cases {
        *body
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = bytes;
        service.set_state(UpdateState::default());
        assert!(
            service.check_now(UpdateChannel::Stable).await.is_err(),
            "{name} 应被拒绝"
        );
        assert_eq!(service.state().phase, UpdatePhase::Failed, "{name}");
    }
    assert_eq!(
        asset_requests.load(Ordering::SeqCst),
        0,
        "被拒绝的清单不得触发资产下载"
    );
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn manifest_timeout_reports_timeout_without_downloading() -> Result<(), Box<dyn Error>> {
    let _env = ENV_LOCK.lock().await;
    let root = sandbox("timeout")?;
    let server =
        start_server(|_request: Request| async { std::future::pending::<Reply>().await }).await?;
    let service = service(&root, &server.base)?;

    let error = service
        .check_now(UpdateChannel::Stable)
        .await
        .err()
        .ok_or("迟到的清单必须超时")?;
    assert_eq!(error.kind(), UpdateFailureKind::CheckTimeout);
    assert_eq!(error.player_message(), "检查更新超时，请检查网络后重试。");
    let state = service.state();
    assert_eq!(state.phase, UpdatePhase::Failed);
    assert_eq!(state.failure, Some(UpdateFailureKind::CheckTimeout));
    assert_eq!(
        state.message.as_deref(),
        Some("检查更新超时，请检查网络后重试。")
    );
    assert!(!root.join("updates/1.0.1.zip.part").exists());
    assert!(!root.join("updates/1.0.1.zip").exists());
    Ok(())
}

#[tokio::test]
async fn resume_uses_range_after_a_dropped_response() -> Result<(), Box<dyn Error>> {
    let _env = ENV_LOCK.lock().await;
    let root = sandbox("resume")?;
    let asset = (0_u8..40).collect::<Vec<_>>();
    let sha = sha256_hex(&asset);
    let manifest = manifest_json("1.0.1", "stable", "asset.zip", &sha, len_u64(&asset));
    let ranges = std::sync::Arc::new(Mutex::new(Vec::new()));
    let asset_requests = std::sync::Arc::new(AtomicUsize::new(0));
    let handler = {
        let asset = asset.clone();
        let manifest = manifest.clone();
        let ranges = ranges.clone();
        let asset_requests = asset_requests.clone();
        move |request: Request| {
            let asset = asset.clone();
            let manifest = manifest.clone();
            let ranges = ranges.clone();
            let asset_requests = asset_requests.clone();
            async move {
                if request.path == "/latest.json" {
                    return Reply::ok(manifest);
                }
                ranges
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(request.range);
                let first = asset_requests.fetch_add(1, Ordering::SeqCst) == 0;
                if first {
                    Reply::Partial {
                        headers: vec![("Content-Length".to_owned(), len_u64(&asset).to_string())],
                        body: asset,
                        keep: 10,
                    }
                } else {
                    let start = request.range.unwrap_or(0);
                    let start_index = usize::try_from(start).unwrap_or_default();
                    let remaining = asset.get(start_index..).unwrap_or_default().to_vec();
                    Reply::Response {
                        status: 206,
                        headers: vec![(
                            "Content-Range".to_owned(),
                            format!(
                                "bytes {start}-{}/{len}",
                                len_u64(&asset) - 1,
                                len = len_u64(&asset)
                            ),
                        )],
                        body: remaining,
                    }
                }
            }
        }
    };
    let server = start_server(handler).await?;
    let service = service(&root, &server.base)?;
    assert!(service.check_now(UpdateChannel::Stable).await.is_err());
    let part = root.join("updates").join("1.0.1.zip.part");
    assert_eq!(fs::read(&part)?.len(), 10, "第一次失败应保留已写入部分");

    assert_eq!(
        service.check_now(UpdateChannel::Stable).await?,
        CheckOutcome::Ready
    );
    assert_eq!(fs::read(root.join("updates/1.0.1.zip"))?, asset);
    assert!(!part.exists());
    let ranges = ranges
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    assert_eq!(ranges.first().copied().flatten(), None);
    assert_eq!(ranges.get(1).copied().flatten(), Some(10));
    Ok(())
}

#[tokio::test]
async fn server_ignoring_range_restarts_from_zero() -> Result<(), Box<dyn Error>> {
    let _env = ENV_LOCK.lock().await;
    let root = sandbox("ignore-range")?;
    let asset = (10_u8..50).collect::<Vec<_>>();
    let sha = sha256_hex(&asset);
    let manifest = manifest_json("1.0.1", "stable", "asset.zip", &sha, len_u64(&asset));
    let handler = {
        let asset = asset.clone();
        let manifest = manifest.clone();
        move |request: Request| {
            let asset = asset.clone();
            let manifest = manifest.clone();
            async move {
                if request.path == "/latest.json" {
                    Reply::ok(manifest)
                } else {
                    Reply::ok(asset)
                }
            }
        }
    };
    let server = start_server(handler).await?;
    let service = service(&root, &server.base)?;
    let part = root.join("updates").join("1.0.1.zip.part");
    fs::create_dir_all(root.join("updates"))?;
    fs::write(&part, &asset[..5])?;
    assert_eq!(
        service.check_now(UpdateChannel::Stable).await?,
        CheckOutcome::Ready
    );
    assert_eq!(fs::read(root.join("updates/1.0.1.zip"))?, asset);
    assert!(!part.exists());
    Ok(())
}

#[tokio::test]
async fn range_not_satisfiable_restarts_from_zero() -> Result<(), Box<dyn Error>> {
    let _env = ENV_LOCK.lock().await;
    let root = sandbox("range-416")?;
    let asset = (10_u8..50).collect::<Vec<_>>();
    let sha = sha256_hex(&asset);
    let manifest = manifest_json("1.0.1", "stable", "asset.zip", &sha, len_u64(&asset));
    let ranges = std::sync::Arc::new(Mutex::new(Vec::new()));
    let handler = {
        let asset = asset.clone();
        let manifest = manifest.clone();
        let ranges = ranges.clone();
        move |request: Request| {
            let asset = asset.clone();
            let manifest = manifest.clone();
            let ranges = ranges.clone();
            async move {
                if request.path == "/latest.json" {
                    return Reply::ok(manifest);
                }
                ranges
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(request.range);
                if request.range.is_some() {
                    Reply::status(416, Vec::new())
                } else {
                    Reply::ok(asset)
                }
            }
        }
    };
    let server = start_server(handler).await?;
    let service = service(&root, &server.base)?;
    let part = root.join("updates").join("1.0.1.zip.part");
    fs::create_dir_all(root.join("updates"))?;
    fs::write(&part, &asset[..5])?;
    assert_eq!(
        service.check_now(UpdateChannel::Stable).await?,
        CheckOutcome::Ready
    );
    assert_eq!(fs::read(root.join("updates/1.0.1.zip"))?, asset);
    let ranges = ranges
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    assert_eq!(ranges, vec![Some(5), None]);
    Ok(())
}

#[tokio::test]
async fn bad_asset_sha_deletes_the_partial_file() -> Result<(), Box<dyn Error>> {
    let _env = ENV_LOCK.lock().await;
    let root = sandbox("bad-sha")?;
    let asset = b"first archive".to_vec();
    let manifest = manifest_json(
        "1.0.1",
        "stable",
        "asset.zip",
        &sha256_hex(b"different archive"),
        len_u64(&asset),
    );
    let handler = {
        let asset = asset.clone();
        let manifest = manifest.clone();
        move |request: Request| {
            let asset = asset.clone();
            let manifest = manifest.clone();
            async move {
                if request.path == "/latest.json" {
                    Reply::ok(manifest)
                } else {
                    Reply::ok(asset)
                }
            }
        }
    };
    let server = start_server(handler).await?;
    let service = service(&root, &server.base)?;
    assert!(service.check_now(UpdateChannel::Stable).await.is_err());
    assert_eq!(service.state().phase, UpdatePhase::Failed);
    assert!(!root.join("updates/1.0.1.zip.part").exists());
    assert!(!root.join("updates/1.0.1.zip").exists());
    Ok(())
}

#[tokio::test]
async fn oversized_asset_deletes_the_partial_file() -> Result<(), Box<dyn Error>> {
    let _env = ENV_LOCK.lock().await;
    let root = sandbox("oversized")?;
    let asset = b"declared archive".to_vec();
    let manifest = manifest_json(
        "1.0.1",
        "stable",
        "asset.zip",
        &sha256_hex(&asset),
        len_u64(&asset),
    );
    let mut oversized = asset.clone();
    oversized.extend_from_slice(b"extra bytes past the manifest size");
    let handler = {
        let manifest = manifest.clone();
        move |request: Request| {
            let manifest = manifest.clone();
            let oversized = oversized.clone();
            async move {
                if request.path == "/latest.json" {
                    Reply::ok(manifest)
                } else {
                    Reply::ok(oversized)
                }
            }
        }
    };
    let server = start_server(handler).await?;
    let service = service(&root, &server.base)?;
    assert!(service.check_now(UpdateChannel::Stable).await.is_err());
    assert!(!root.join("updates/1.0.1.zip.part").exists());
    assert!(!root.join("updates/1.0.1.zip").exists());
    Ok(())
}

#[tokio::test]
async fn channel_switch_check_uses_the_new_channel() -> Result<(), Box<dyn Error>> {
    let _env = ENV_LOCK.lock().await;
    let root = sandbox("beta")?;
    let asset = b"beta archive".to_vec();
    let sha = sha256_hex(&asset);
    let manifest = manifest_json("1.0.1", "beta", "asset.zip", &sha, len_u64(&asset));
    let handler = {
        let asset = asset.clone();
        let manifest = manifest.clone();
        move |request: Request| {
            let asset = asset.clone();
            let manifest = manifest.clone();
            async move {
                if request.path == "/latest.json" {
                    Reply::ok(manifest)
                } else {
                    Reply::ok(asset)
                }
            }
        }
    };
    let server = start_server(handler).await?;
    let service = service(&root, &server.base)?;
    assert_eq!(
        service
            .check_after_channel_switch(UpdateChannel::Beta)
            .await?,
        CheckOutcome::Ready
    );
    let state = service.state();
    assert_eq!(state.channel, Some(UpdateChannel::Beta));
    assert_eq!(state.downloaded_version.as_deref(), Some("1.0.1"));
    Ok(())
}

#[tokio::test]
async fn beta_manifest_older_than_current_reports_older_relation_without_download()
-> Result<(), Box<dyn Error>> {
    let _env = ENV_LOCK.lock().await;
    let root = sandbox("older-beta")?;
    let asset = b"old beta archive".to_vec();
    let sha = sha256_hex(&asset);
    let manifest = manifest_json(
        "1.0.1-beta.20261215.1",
        "beta",
        "asset.zip",
        &sha,
        len_u64(&asset),
    );
    let asset_requests = std::sync::Arc::new(AtomicUsize::new(0));
    let handler = {
        let manifest = manifest.clone();
        let asset_requests = asset_requests.clone();
        move |request: Request| {
            let manifest = manifest.clone();
            let asset_requests = asset_requests.clone();
            async move {
                if request.path == "/latest.json" {
                    Reply::ok(manifest)
                } else {
                    asset_requests.fetch_add(1, Ordering::SeqCst);
                    Reply::status(404, Vec::new())
                }
            }
        }
    };
    let server = start_server(handler).await?;
    let service =
        AppUpdateService::for_tests(&root, "1.0.6", &format!("{}/latest.json", server.base))?;
    assert_eq!(
        service
            .check_after_channel_switch(UpdateChannel::Beta)
            .await?,
        CheckOutcome::UpToDate
    );
    let state = service.state();
    assert_eq!(state.phase, UpdatePhase::UpToDate);
    assert_eq!(state.channel, Some(UpdateChannel::Beta));
    assert_eq!(state.version_relation, VersionRelation::Older);
    assert_eq!(state.version.as_deref(), Some("1.0.1-beta.20261215.1"));
    assert_eq!(asset_requests.load(Ordering::SeqCst), 0);
    Ok(())
}

#[tokio::test]
async fn channel_switch_clears_old_skip_and_stale_download() -> Result<(), Box<dyn Error>> {
    let _env = ENV_LOCK.lock().await;
    let root = sandbox("channel-cleanup")?;
    let updates = root.join("updates");
    fs::create_dir_all(&updates)?;
    let stale = updates.join("1.0.1.zip");
    let part = updates.join("1.0.1.zip.part");
    fs::write(&stale, b"old archive")?;
    fs::write(&part, b"old part")?;
    let asset = b"old beta archive".to_vec();
    let sha = sha256_hex(&asset);
    let manifest = manifest_json(
        "1.0.1-beta.20261215.1",
        "beta",
        "asset.zip",
        &sha,
        len_u64(&asset),
    );
    let handler = move |request: Request| {
        let manifest = manifest.clone();
        async move {
            if request.path == "/latest.json" {
                Reply::ok(manifest)
            } else {
                Reply::status(404, Vec::new())
            }
        }
    };
    let server = start_server(handler).await?;
    let service =
        AppUpdateService::for_tests(&root, "1.0.6", &format!("{}/latest.json", server.base))?;
    service.set_state(UpdateState {
        phase: UpdatePhase::Ready,
        channel: Some(UpdateChannel::Stable),
        version: Some("1.0.1".into()),
        skipped_version: Some("1.0.1-beta.20261215.1".into()),
        downloaded_version: Some("1.0.1".into()),
        downloaded_path: Some(stale.to_string_lossy().into_owned()),
        sha256: Some("a".repeat(64)),
        downloaded_bytes: 3,
        ..UpdateState::default()
    });
    assert_eq!(
        service
            .check_after_channel_switch(UpdateChannel::Beta)
            .await?,
        CheckOutcome::UpToDate
    );
    let channel_state = service.state();
    assert_eq!(channel_state.channel, Some(UpdateChannel::Beta));
    assert_eq!(channel_state.phase, UpdatePhase::UpToDate);
    assert_eq!(channel_state.version_relation, VersionRelation::Older);
    assert!(channel_state.skipped_version.is_none());
    assert!(channel_state.downloaded_version.is_none());
    assert!(channel_state.downloaded_path.is_none());
    assert!(channel_state.sha256.is_none());
    assert_eq!(channel_state.downloaded_bytes, 0);
    assert!(!stale.exists());
    assert!(!part.exists());
    Ok(())
}

#[tokio::test]
async fn channel_switch_cancels_running_check_and_applies_new_channel() -> Result<(), Box<dyn Error>>
{
    let _env = ENV_LOCK.lock().await;
    let root = sandbox("channel-race")?;
    let asset = b"archive".to_vec();
    let sha = sha256_hex(&asset);
    let stable_manifest = manifest_json("1.0.7", "stable", "asset.zip", &sha, len_u64(&asset));
    let beta_manifest = manifest_json(
        "1.0.1-beta.20261215.1",
        "beta",
        "asset.zip",
        &sha,
        len_u64(&asset),
    );
    let handler = {
        let stable_manifest = stable_manifest.clone();
        let beta_manifest = beta_manifest.clone();
        move |request: Request| {
            let stable_manifest = stable_manifest.clone();
            let beta_manifest = beta_manifest.clone();
            async move {
                if request.path != "/latest.json" {
                    return Reply::status(404, Vec::new());
                }
                if request.target.ends_with("channel=stable") {
                    tokio::time::sleep(Duration::from_millis(150)).await;
                    Reply::ok(stable_manifest)
                } else {
                    Reply::ok(beta_manifest)
                }
            }
        }
    };
    let server = start_server(handler).await?;
    let service =
        AppUpdateService::for_tests(&root, "1.0.6", &format!("{}/latest.json", server.base))?;
    let first = tokio::spawn({
        let service = service.clone();
        async move { service.check_now(UpdateChannel::Stable).await }
    });
    tokio::time::sleep(Duration::from_millis(30)).await;
    assert_eq!(
        service
            .check_after_channel_switch(UpdateChannel::Beta)
            .await?,
        CheckOutcome::UpToDate
    );
    assert_eq!(first.await??, CheckOutcome::Cancelled);
    let state = service.state();
    assert_eq!(state.channel, Some(UpdateChannel::Beta));
    assert_eq!(state.phase, UpdatePhase::UpToDate);
    assert_eq!(state.version_relation, VersionRelation::Older);
    assert_eq!(state.version.as_deref(), Some("1.0.1-beta.20261215.1"));
    Ok(())
}

#[tokio::test]
async fn second_check_while_running_is_busy() -> Result<(), Box<dyn Error>> {
    let _env = ENV_LOCK.lock().await;
    let root = sandbox("busy")?;
    let asset = b"busy archive".to_vec();
    let sha = sha256_hex(&asset);
    let manifest = manifest_json("1.0.1", "stable", "asset.zip", &sha, len_u64(&asset));
    let handler = {
        let asset = asset.clone();
        let manifest = manifest.clone();
        move |request: Request| {
            let asset = asset.clone();
            let manifest = manifest.clone();
            async move {
                if request.path == "/latest.json" {
                    tokio::time::sleep(Duration::from_millis(150)).await;
                    Reply::ok(manifest)
                } else {
                    Reply::ok(asset)
                }
            }
        }
    };
    let server = start_server(handler).await?;
    let service = service(&root, &server.base)?;
    let first = tokio::spawn({
        let service = service.clone();
        async move { service.check_now(UpdateChannel::Stable).await }
    });
    tokio::time::sleep(Duration::from_millis(30)).await;
    assert_eq!(
        service.check_now(UpdateChannel::Stable).await?,
        CheckOutcome::Busy
    );
    assert_eq!(first.await??, CheckOutcome::Ready);
    Ok(())
}

#[tokio::test]
async fn cancelling_a_manifest_check_returns_to_idle_without_backoff() -> Result<(), Box<dyn Error>>
{
    let _env = ENV_LOCK.lock().await;
    let root = sandbox("cancel-check")?;
    let asset = (0_u8..16).collect::<Vec<_>>();
    let sha = sha256_hex(&asset);
    let manifest = manifest_json("1.0.1", "stable", "asset.zip", &sha, len_u64(&asset));
    let handler = {
        let manifest = manifest.clone();
        move |request: Request| {
            let manifest = manifest.clone();
            async move {
                if request.path == "/latest.json" {
                    return Reply::Stream {
                        headers: Vec::new(),
                        chunks: manifest.chunks(4).map(<[u8]>::to_vec).collect(),
                        delay: Duration::from_millis(50),
                    };
                }
                Reply::ok(Vec::new())
            }
        }
    };
    let server = start_server(handler).await?;
    let service = service(&root, &server.base)?;
    let task = tokio::spawn({
        let service = service.clone();
        async move { service.check_now(UpdateChannel::Stable).await }
    });
    tokio::time::sleep(Duration::from_millis(30)).await;
    assert!(service.cancel());
    assert_eq!(task.await??, CheckOutcome::Cancelled);
    let state = service.state();
    assert_eq!(state.phase, UpdatePhase::Idle);
    assert_eq!(state.failure_count, 0);
    assert_eq!(state.next_check_at, None);
    Ok(())
}

#[tokio::test]
async fn cancel_keeps_the_partial_file() -> Result<(), Box<dyn Error>> {
    let _env = ENV_LOCK.lock().await;
    let root = sandbox("cancel")?;
    let asset = (0_u8..40).collect::<Vec<_>>();
    let sha = sha256_hex(&asset);
    let manifest = manifest_json("1.0.1", "stable", "asset.zip", &sha, len_u64(&asset));
    let handler = {
        let asset = asset.clone();
        let manifest = manifest.clone();
        move |request: Request| {
            let asset = asset.clone();
            let manifest = manifest.clone();
            async move {
                if request.path == "/latest.json" {
                    return Reply::ok(manifest);
                }
                Reply::Stream {
                    headers: vec![("Content-Length".to_owned(), len_u64(&asset).to_string())],
                    chunks: asset.chunks(4).map(<[u8]>::to_vec).collect(),
                    delay: Duration::from_millis(25),
                }
            }
        }
    };
    let server = start_server(handler).await?;
    let service = service(&root, &server.base)?;
    let part = root.join("updates/1.0.1.zip.part");
    let task = tokio::spawn({
        let service = service.clone();
        async move { service.check_now(UpdateChannel::Stable).await }
    });
    let mut written = 0;
    for _ in 0..200 {
        written = fs::metadata(&part).map_or(0, |metadata| metadata.len());
        if written > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(written > 0, "取消前应已写入部分字节");
    assert_eq!(service.state().phase, UpdatePhase::Downloading);
    assert!(service.cancel());
    assert_eq!(task.await??, CheckOutcome::Cancelled);
    let state = service.state();
    assert_eq!(state.phase, UpdatePhase::Available);
    let written = fs::read(&part)?;
    assert_ne!(written, Vec::<u8>::new());
    assert!(len_u64(&written) < len_u64(&asset));
    Ok(())
}

#[tokio::test]
async fn auto_check_respects_the_24_hour_window() -> Result<(), Box<dyn Error>> {
    let _env = ENV_LOCK.lock().await;
    let root = sandbox("auto-window")?;
    let handler = |_request: Request| async move { Reply::status(500, Vec::new()) };
    let server = start_server(handler).await?;
    let service = service(&root, &server.base)?;
    service.set_state(UpdateState {
        last_check_at: Some(unix_now() - 60 * 60),
        ..UpdateState::default()
    });
    let preferences = AppUpdateSettings {
        auto_check: true,
        channel: UpdateChannel::Stable,
    };
    assert_eq!(
        service.auto_check_if_due(preferences).await?,
        CheckOutcome::Skipped
    );
    service.set_state(UpdateState {
        next_check_at: Some(unix_now() + 60 * 60),
        ..UpdateState::default()
    });
    assert_eq!(
        service.auto_check_if_due(preferences).await?,
        CheckOutcome::Skipped
    );
    Ok(())
}

#[tokio::test]
async fn manual_check_ignores_backoff() -> Result<(), Box<dyn Error>> {
    let _env = ENV_LOCK.lock().await;
    let root = sandbox("manual")?;
    let manifest = manifest_json("1.0.0", "stable", "asset.zip", &"a".repeat(64), 10);
    let handler = move |request: Request| {
        let manifest = manifest.clone();
        async move {
            if request.path == "/latest.json" {
                Reply::ok(manifest)
            } else {
                Reply::status(404, Vec::new())
            }
        }
    };
    let server = start_server(handler).await?;
    let service = service(&root, &server.base)?;
    service.set_state(UpdateState {
        next_check_at: Some(unix_now() + 24 * 60 * 60),
        ..UpdateState::default()
    });
    assert_eq!(
        service
            .check_after_channel_switch(UpdateChannel::Stable)
            .await?,
        CheckOutcome::UpToDate
    );
    Ok(())
}

#[tokio::test]
async fn auto_check_respects_preferences_and_environment() -> Result<(), Box<dyn Error>> {
    let _env = ENV_LOCK.lock().await;
    let root = sandbox("auto-off")?;
    let service = AppUpdateService::for_tests(&root, "1.0.0", "http://127.0.0.1:9/latest.json")?;
    assert_eq!(
        service
            .auto_check_if_due(AppUpdateSettings {
                auto_check: false,
                channel: UpdateChannel::Stable,
            })
            .await?,
        CheckOutcome::Skipped
    );
    let mut guard = EnvGuard::new();
    guard.set("GENSHIN_GO_APP_UPDATE_AUTO_CHECK", Some("off"));
    assert_eq!(
        service
            .auto_check_if_due(AppUpdateSettings {
                auto_check: true,
                channel: UpdateChannel::Stable,
            })
            .await?,
        CheckOutcome::Skipped
    );
    Ok(())
}

#[tokio::test]
async fn loopback_sequence_drives_valid_corrupt_timeout_and_up_to_date()
-> Result<(), Box<dyn Error>> {
    let _env = ENV_LOCK.lock().await;
    let root = sandbox("sequence")?;
    let asset = b"fixture update archive".to_vec();
    let sha = sha256_hex(&asset);
    let valid = manifest_json("1.0.1", "stable", "asset.zip", &sha, len_u64(&asset));
    let up_to_date = manifest_json("1.0.0", "stable", "asset.zip", &sha, len_u64(&asset));
    let requests = std::sync::Arc::new(AtomicUsize::new(0));
    let handler = {
        let requests = requests.clone();
        let asset = asset.clone();
        let valid = valid.clone();
        let up_to_date = up_to_date.clone();
        move |request: Request| {
            let requests = requests.clone();
            let asset = asset.clone();
            let valid = valid.clone();
            let up_to_date = up_to_date.clone();
            async move {
                match request.path.as_str() {
                    "/latest.json" => {
                        let index = requests.fetch_add(1, Ordering::SeqCst);
                        match index {
                            0 => Reply::ok(valid),
                            1 => Reply::ok(br#"{"schema":1,"broken":"#.to_vec()),
                            2 => Reply::status(504, Vec::new()),
                            _ => Reply::ok(up_to_date),
                        }
                    }
                    "/asset.zip" => Reply::ok(asset),
                    _ => Reply::status(404, Vec::new()),
                }
            }
        }
    };
    let server = start_server(handler).await?;
    let mut guard = EnvGuard::new();
    guard.set(
        "GENSHIN_GO_APP_UPDATE_URL",
        Some(&format!("{}/latest.json", server.base)),
    );
    let app_data = AppDataDir::new(&root)?;
    let service = AppUpdateService::open(&app_data)?;

    assert_eq!(
        service.check_now(UpdateChannel::Stable).await?,
        CheckOutcome::Ready
    );
    let corrupt = service
        .check_now(UpdateChannel::Stable)
        .await
        .err()
        .ok_or("损坏清单应失败")?;
    assert_eq!(corrupt.kind(), UpdateFailureKind::ManifestInvalid);
    let timeout = service
        .check_now(UpdateChannel::Stable)
        .await
        .err()
        .ok_or("504 应失败")?;
    assert_eq!(timeout.kind(), UpdateFailureKind::CheckTimeout);
    assert_eq!(service.state().failure_count, 2, "两次失败应累计退避次数");
    assert_eq!(
        service.check_now(UpdateChannel::Stable).await?,
        CheckOutcome::UpToDate
    );
    assert_eq!(requests.load(Ordering::SeqCst), 4);
    Ok(())
}

#[tokio::test]
async fn startup_cleanup_expires_parts_and_forgets_missing_archives() -> Result<(), Box<dyn Error>>
{
    let _env = ENV_LOCK.lock().await;
    let root = sandbox("cleanup")?;
    let updates = root.join("updates");
    fs::create_dir_all(&updates)?;
    let old_part = updates.join("1.0.1.zip.part");
    let fresh_part = updates.join("1.0.2.zip.part");
    let orphan_zip = updates.join("1.0.0.zip");
    let state_temp = updates.join(".state.json.999.123.1.tmp");
    fs::write(&old_part, b"old")?;
    fs::write(&fresh_part, b"fresh")?;
    fs::write(&orphan_zip, b"orphan")?;
    fs::write(&state_temp, b"killed mid-write")?;
    let old_time = SystemTime::now()
        .checked_sub(Duration::from_secs(PART_RETENTION_SECS + 60))
        .ok_or("时间计算失败")?;
    File::options()
        .write(true)
        .open(&old_part)?
        .set_modified(old_time)?;
    let state = UpdateState {
        phase: UpdatePhase::Ready,
        downloaded_version: Some("1.0.1".into()),
        downloaded_path: Some(updates.join("missing.zip").to_string_lossy().into_owned()),
        sha256: Some("a".repeat(64)),
        downloaded_bytes: 3,
        ..UpdateState::default()
    };
    fs::write(
        updates.join("state.json"),
        serde_json::to_vec(&state).unwrap_or_default(),
    )?;
    let mut guard = EnvGuard::new();
    guard.set(
        "GENSHIN_GO_APP_UPDATE_URL",
        Some("http://127.0.0.1:9/latest.json"),
    );
    let service = AppUpdateService::open(&AppDataDir::new(&root)?)?;
    assert!(!old_part.exists(), "7 天前的 .part 应被清理");
    assert!(fresh_part.exists(), "新 .part 应保留");
    assert!(!orphan_zip.exists(), "状态未引用的旧完整包应被清理");
    assert!(!state_temp.exists(), "被杀进程留下的状态临时文件应被清理");
    let state = service.state();
    assert_eq!(state.phase, UpdatePhase::Idle);
    assert!(state.downloaded_path.is_none());
    assert!(state.downloaded_version.is_none());
    assert!(state.sha256.is_none());
    Ok(())
}
