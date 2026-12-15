//! Runtime hot-update lifecycle for the self-hosted encyclopedia pack.
//!
//! The static catalog lives in [`super::catalog`]; this module only resolves
//! where the active pack comes from, keeps the visible status, and delegates
//! cache, transport, checksum, and fallback to the shared resource lifecycle.

use super::catalog::Data;
use crate::{
    http::{self, Client, Transport},
    local_db::AppDataDir,
    resource::{self, Config as ResourceConfig, Format, Labels, Pending as ResourcePending, Store},
};
use genshin_data::container::{DocumentMeta, GamePack};
use genshin_data::entities::EntityCatalog;
use std::{
    fs,
    future::Future,
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, RwLock,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

/// The versioned self-hosted release asset of the typed game resource pack.
pub(crate) const DATA_URL: &str =
    "https://github.com/IannTao/genshin-go/releases/download/genshin-db/encyclopedia-v3.json";
/// The bundled pack, raw-deflate compressed (see [`bundled_bytes`]).
const BUNDLED: &[u8] = include_bytes!("../../../../assets/encyclopedia-v3.json.deflate");
pub(crate) const CACHE_TTL_SECS: u64 = 24 * 60 * 60;
const MAX_DOCUMENT_BYTES: usize = genshin_data::container::MAX_DOCUMENT_BYTES;
const LABELS: Labels = Labels {
    name: "游戏资料包",
    baseline: "内置资料包",
};

/// Where the active snapshot came from.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Source {
    Downloaded,
    Cache,
    Bundled,
    Local,
}

impl Source {
    /// Returns a player-readable Chinese source name.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Downloaded => "在线更新",
            Self::Cache => "本地缓存",
            Self::Bundled => "内置资料包",
            Self::Local => "自定义资料包",
        }
    }
}

/// A snapshot of the loader's visible state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Status {
    pub source: Source,
    pub game_version: String,
    pub fetched_at: Option<u64>,
    pub checked_at: Option<u64>,
    pub warning: Option<String>,
    pub updating: bool,
}

/// The outcome of one manual or background update attempt.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RefreshOutcome {
    Updated,
    Failed(String),
    LocalOverride,
    Busy,
}

/// Shared runtime handle for the active encyclopedia snapshot.
#[derive(Clone)]
pub struct Encyclopedia {
    inner: Arc<Inner>,
}

struct Inner {
    snapshot: RwLock<Snapshot>,
    status: Mutex<Status>,
    resource: Store<PackFormat>,
    local: bool,
    refreshing: AtomicBool,
    revision: AtomicU64,
}

struct Startup {
    local: bool,
    snapshot: Snapshot,
    source: Source,
    game_version: String,
    fetched_at: Option<u64>,
    checked_at: Option<u64>,
    warning: Option<String>,
}

/// The active snapshot, parsed only when a page first asks for it.
enum Snapshot {
    /// Not parsed yet: `open` only resolved where the pack comes from.
    Pending(Pending),
    Ready(Arc<Data>),
}

/// Where a pending snapshot loads its pack from.
#[derive(Clone, Debug)]
enum Pending {
    /// The pack embedded in the executable.
    Bundled,
    /// The cache file written by an earlier download.
    Cache,
}

/// What loading one pending pack produced.
struct Loaded {
    data: Arc<Data>,
    source: Source,
    warning: Option<String>,
}

struct PackFormat;

impl Format for PackFormat {
    type Data = Data;

    fn parse(bytes: &[u8]) -> Result<Data, String> {
        Data::parse(bytes)
    }

    fn version(data: &Data) -> &str {
        data.game_version()
    }
}

impl Pending {
    /// Parses the pending pack, falling back to the bundled baseline exactly as
    /// an eager `open` did when a cache turned out to be unusable.
    fn load(&self, resource: &Store<PackFormat>) -> Result<Loaded, String> {
        match self {
            Self::Bundled => Ok(Loaded {
                data: resource.baseline()?,
                source: Source::Bundled,
                warning: None,
            }),
            Self::Cache => match resource.read_cache() {
                Ok(Some(cached)) => Ok(Loaded {
                    data: cached.data,
                    source: Source::Cache,
                    warning: None,
                }),
                Ok(None) => Ok(Loaded {
                    data: resource.baseline()?,
                    source: Source::Bundled,
                    warning: Some("本地游戏资料包缓存已不存在；已使用内置资料包".into()),
                }),
                Err(error) => Ok(Loaded {
                    data: resource.baseline()?,
                    source: Source::Bundled,
                    warning: Some(format!(
                        "本地游戏资料包缓存不可用：{error}；已使用内置资料包"
                    )),
                }),
            },
        }
    }
}

impl Encyclopedia {
    /// Loads the override, local cache or bundled baseline without touching the network.
    pub fn open(app_data: &AppDataDir) -> Result<Self, String> {
        Self::open_with(app_data.encyclopedia_v3_path(), local_override())
    }

    /// Returns the active validated snapshot, parsing a pending pack on first use.
    ///
    /// `open` reads only the pack's header; the pack is parsed the first time a
    /// page asks for it, and every later call clones the same snapshot. The
    /// workbench builds every page at startup today, so the first ask happens
    /// during the first frame instead of inside `open`.
    pub fn data(&self) -> Result<Arc<Data>, String> {
        {
            let guard = match self.inner.snapshot.read() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            if let Snapshot::Ready(data) = &*guard {
                return Ok(Arc::clone(data));
            }
        }

        let mut guard = match self.inner.snapshot.write() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let pending = match &*guard {
            Snapshot::Ready(data) => return Ok(Arc::clone(data)),
            Snapshot::Pending(pending) => pending.clone(),
        };
        // Parse while holding the write lock: a second caller waits for this
        // result instead of parsing the same pack again.
        log::info!("首次解析游戏资料包");
        let loaded = pending.load(&self.inner.resource)?;
        self.update_status(|status| {
            status.source = loaded.source;
            loaded
                .data
                .game_version()
                .clone_into(&mut status.game_version);
            if loaded.warning.is_some() {
                status.warning = loaded.warning;
            }
        });
        *guard = Snapshot::Ready(Arc::clone(&loaded.data));
        Ok(loaded.data)
    }

    /// Returns the current visible status.
    pub fn status(&self) -> Status {
        self.inner.status.lock().map_or_else(
            |poisoned| poisoned.into_inner().clone(),
            |guard| guard.clone(),
        )
    }

    /// Returns a monotonically increasing snapshot revision for UI invalidation.
    pub fn revision(&self) -> u64 {
        self.inner.revision.load(Ordering::SeqCst)
    }

    /// Reports whether the cache is absent, stale or from the future.
    pub fn needs_refresh(&self) -> bool {
        self.needs_refresh_at(unix_now())
    }

    /// Reports whether an update is due at the supplied Unix time.
    pub fn needs_refresh_at(&self, now: u64) -> bool {
        if self.inner.local {
            return false;
        }
        self.inner
            .resource
            .needs_refresh(self.status().fetched_at, now)
    }

    /// Downloads, validates and atomically applies a new data pack.
    pub async fn refresh(&self) -> RefreshOutcome {
        let transport = LiveTransport {
            http: Client::default(),
        };
        self.refresh_with_transport(unix_now(), &transport).await
    }

    /// Runs one refresh through an explicit transport seam.
    pub(super) async fn refresh_with_transport<T: Transport>(
        &self,
        now: u64,
        transport: &T,
    ) -> RefreshOutcome {
        if self.inner.local {
            return RefreshOutcome::LocalOverride;
        }
        let Some(_guard) = RefreshGuard::acquire(&self.inner.refreshing) else {
            return RefreshOutcome::Busy;
        };
        self.update_status(|status| status.updating = true);
        match self.inner.resource.refresh(now, transport).await {
            Ok(data) => {
                let version = data.game_version().to_owned();
                self.swap(data);
                self.update_status(|status| {
                    status.source = Source::Downloaded;
                    status.game_version = version;
                    status.fetched_at = Some(now);
                    status.checked_at = Some(now);
                    status.warning = None;
                    status.updating = false;
                });
                self.inner.revision.fetch_add(1, Ordering::SeqCst);
                RefreshOutcome::Updated
            }
            Err(error) => {
                log::warn!("游戏资料包更新失败：{error}");
                let current = self.status();
                let message = refresh_warning(&error, current.source, &current.game_version);
                self.update_status(|status| {
                    status.checked_at = Some(now);
                    status.warning = Some(message);
                    status.updating = false;
                });
                RefreshOutcome::Failed(error.to_string())
            }
        }
    }

    /// Deletes the downloaded pack and falls back to the bundled baseline.
    ///
    /// The cache is first renamed to a sibling file and only then removed, so a
    /// failed removal can restore the original name and keep the previous pack.
    /// Only `<data>/encyclopedia-v3.json` is touched; the database, image cache
    /// and settings stay as they are.
    pub fn reset_cache(&self) -> Result<(), String> {
        self.reset_cache_with(
            |from, to| fs::rename(from, to),
            |path| fs::remove_file(path),
        )
    }

    pub(super) fn reset_cache_with<R, D>(&self, mut rename: R, remove: D) -> Result<(), String>
    where
        R: FnMut(&Path, &Path) -> io::Result<()>,
        D: FnOnce(&Path) -> io::Result<()>,
    {
        if self.inner.local {
            return Err("当前使用自定义资料包，资料包缓存保持不变".into());
        }
        let Some(_guard) = RefreshGuard::acquire(&self.inner.refreshing) else {
            return Err("正在检查更新，请稍候再重置；资料包缓存保持不变".into());
        };
        let data = self
            .inner
            .resource
            .baseline()
            .map_err(|error| format!("{error}；资料包缓存保持不变"))?;
        let cache_path = self.inner.resource.cache_path();
        let backup_path = reset_backup_path(cache_path);
        match rename(cache_path, &backup_path) {
            Ok(()) => {
                if let Err(error) = remove(&backup_path) {
                    return match rename(&backup_path, cache_path) {
                        Ok(()) => Err(format!("删除资料包缓存失败：{error}；原缓存已保留")),
                        Err(rollback) => Err(format!(
                            "删除资料包缓存失败：{error}；恢复原缓存也失败：{rollback}"
                        )),
                    };
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!("重命名资料包缓存失败：{error}；原缓存已保留"));
            }
        }

        let version = data.game_version().to_owned();
        self.swap(data);
        self.update_status(|status| {
            status.source = Source::Bundled;
            status.game_version = version;
            status.fetched_at = None;
            status.checked_at = None;
            status.warning = None;
            status.updating = false;
        });
        self.inner.revision.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    /// Creates the runtime handle for an explicit cache path and override.
    ///
    /// Only a local override is parsed here (it is a developer hook whose
    /// validity the caller wants to see immediately); the cache and bundled
    /// packs stay pending until a page asks for [`Encyclopedia::data`].
    pub(super) fn open_with(
        cache_path: PathBuf,
        local_override: Result<Option<PathBuf>, String>,
    ) -> Result<Self, String> {
        Self::open_with_url(cache_path, local_override, data_url())
    }

    /// Opens the runtime against an explicit release URL.
    ///
    /// Only tests use this to point the real HTTP downloader at a loopback
    /// fixture; the production entry point always resolves [`DATA_URL`] (or its
    /// documented environment override).
    #[expect(
        clippy::needless_pass_by_value,
        clippy::too_many_lines,
        reason = "the constructor owns its startup inputs and one match keeps every provenance branch visible"
    )]
    pub(super) fn open_with_url(
        cache_path: PathBuf,
        local_override: Result<Option<PathBuf>, String>,
        url: String,
    ) -> Result<Self, String> {
        let resource = Store::<PackFormat>::new(ResourceConfig {
            cache_path: &cache_path,
            url: &url,
            bundled: BUNDLED,
            labels: LABELS,
            ttl_secs: CACHE_TTL_SECS,
            max_bytes: MAX_DOCUMENT_BYTES,
        });
        match local_override {
            Ok(Some(path)) => {
                let data = fs::read(&path)
                    .map_err(|error| {
                        format!(
                            "读取自定义游戏资料包失败：{}",
                            crate::player_error::io(&error)
                        )
                    })
                    .and_then(|bytes| Data::parse(&bytes));
                return match data {
                    Ok(data) => Ok(Self::new(
                        Startup {
                            local: true,
                            game_version: data.game_version().to_owned(),
                            snapshot: Snapshot::Ready(Arc::new(data)),
                            source: Source::Local,
                            fetched_at: None,
                            checked_at: None,
                            warning: None,
                        },
                        resource,
                    )),
                    Err(error) => {
                        let data = resource.baseline()?;
                        Ok(Self::new(
                            Startup {
                                local: true,
                                game_version: data.game_version().to_owned(),
                                snapshot: Snapshot::Ready(data),
                                source: Source::Bundled,
                                fetched_at: None,
                                checked_at: None,
                                warning: Some(format!(
                                    "自定义游戏资料包不可用：{error}；已使用内置资料包"
                                )),
                            },
                            resource,
                        ))
                    }
                };
            }
            Err(error) => {
                let data = resource.baseline()?;
                return Ok(Self::new(
                    Startup {
                        local: true,
                        game_version: data.game_version().to_owned(),
                        snapshot: Snapshot::Ready(data),
                        source: Source::Bundled,
                        fetched_at: None,
                        checked_at: None,
                        warning: Some(format!("自定义游戏资料包不可用：{error}；已使用内置资料包")),
                    },
                    resource,
                ));
            }
            Ok(None) => {}
        }

        match resource.peek() {
            Ok(ResourcePending::Cache(meta)) => Ok(Self::new(
                Startup {
                    local: false,
                    game_version: meta.version,
                    snapshot: Snapshot::Pending(Pending::Cache),
                    source: Source::Cache,
                    fetched_at: Some(meta.fetched_at),
                    checked_at: None,
                    warning: None,
                },
                resource,
            )),
            Ok(ResourcePending::Baseline { version }) => Ok(Self::new(
                Startup {
                    local: false,
                    game_version: version,
                    snapshot: Snapshot::Pending(Pending::Bundled),
                    source: Source::Bundled,
                    fetched_at: None,
                    checked_at: None,
                    warning: None,
                },
                resource,
            )),
            Err(error) => {
                let version = resource.baseline_version().unwrap_or_default();
                Ok(Self::new(
                    Startup {
                        local: false,
                        game_version: version,
                        snapshot: Snapshot::Pending(Pending::Bundled),
                        source: Source::Bundled,
                        fetched_at: None,
                        checked_at: None,
                        warning: Some(format!(
                            "本地游戏资料包缓存不可用：{error}；已使用内置资料包"
                        )),
                    },
                    resource,
                ))
            }
        }
    }

    fn new(startup: Startup, resource: Store<PackFormat>) -> Self {
        let Startup {
            local,
            snapshot,
            source,
            game_version,
            fetched_at,
            checked_at,
            warning,
        } = startup;
        let status = Status {
            source,
            game_version,
            fetched_at,
            checked_at,
            warning,
            updating: false,
        };
        Self {
            inner: Arc::new(Inner {
                snapshot: RwLock::new(snapshot),
                status: Mutex::new(status),
                resource,
                local,
                refreshing: AtomicBool::new(false),
                revision: AtomicU64::new(0),
            }),
        }
    }

    fn swap(&self, data: Arc<Data>) {
        match self.inner.snapshot.write() {
            Ok(mut guard) => *guard = Snapshot::Ready(data),
            Err(poisoned) => *poisoned.into_inner() = Snapshot::Ready(data),
        }
    }

    fn update_status(&self, update: impl FnOnce(&mut Status)) {
        match self.inner.status.lock() {
            Ok(mut guard) => update(&mut guard),
            Err(poisoned) => update(&mut poisoned.into_inner()),
        }
    }
}

/// Turns a technical refresh failure into a calm player-facing status line.
///
/// The detailed error still goes to the log and to the returned
/// [`RefreshOutcome::Failed`] payload; the Library card only shows this summary
/// so players see what stayed usable instead of checksum or transport terms.
fn refresh_warning(error: &resource::Error, source: Source, version: &str) -> String {
    let reason = match error.kind() {
        resource::Kind::Timeout => "检查更新超时，请稍后再试",
        resource::Kind::CacheWrite => "无法保存新资料包",
        _ => "新资料包暂时不可用",
    };
    format!("{reason}，已继续使用{}（版本 {version}）。", source.label())
}

struct RefreshGuard<'a>(&'a AtomicBool);

impl<'a> RefreshGuard<'a> {
    fn acquire(flag: &'a AtomicBool) -> Option<Self> {
        if flag.swap(true, Ordering::SeqCst) {
            None
        } else {
            Some(Self(flag))
        }
    }
}

impl Drop for RefreshGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Builds an unused sibling name for the temporary move before cache deletion.
fn reset_backup_path(cache_path: &Path) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let name = cache_path
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .unwrap_or("encyclopedia-v3.json");
    cache_path.with_file_name(format!(".{name}.reset-{}-{stamp}", std::process::id()))
}

/// Inflates the data pack shipped inside the executable.
pub fn bundled_bytes() -> Result<Vec<u8>, String> {
    resource::inflate_baseline(BUNDLED, MAX_DOCUMENT_BYTES)
}

fn local_override() -> Result<Option<PathBuf>, String> {
    local_path(std::env::var_os("GENSHIN_GO_ENCYCLOPEDIA"))
}

pub(crate) fn local_path(value: Option<std::ffi::OsString>) -> Result<Option<PathBuf>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let path = PathBuf::from(value);
    if !path.is_absolute() {
        return Err(format!(
            "GENSHIN_GO_ENCYCLOPEDIA 必须是绝对路径：{}",
            path.display()
        ));
    }
    Ok(Some(path))
}

fn data_url() -> String {
    std::env::var("GENSHIN_GO_ENCYCLOPEDIA_URL")
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DATA_URL.to_owned())
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

/// Serves a comma-separated response sequence for offline update tests:
/// `valid` returns the bundled pack, `invalid` fails the download.
fn fixture_response() -> Option<Result<Vec<u8>, http::Error>> {
    static STEP: AtomicUsize = AtomicUsize::new(0);
    let sequence = std::env::var("GENSHIN_GO_ENCYCLOPEDIA_FIXTURE").ok()?;
    let steps = sequence
        .split(',')
        .map(str::trim)
        .filter(|step| !step.is_empty())
        .collect::<Vec<_>>();
    if steps.is_empty() {
        return None;
    }
    let index = STEP.fetch_add(1, Ordering::SeqCst).min(steps.len() - 1);
    Some(match steps[index] {
        "valid" => fixture_pack().map_err(|error| {
            log::warn!("资料包夹具无法生成：{error}");
            http::Error::Response
        }),
        "corrupt" => Ok(br#"{"format":"broken"}"#.to_vec()),
        "timeout" => Err(http::Error::Timeout),
        "invalid" => Err(http::Error::Connect),
        _ => Err(http::Error::Response),
    })
}

/// Re-stamps the bundled pack as version 7.3 through the shared container.
fn fixture_pack() -> Result<Vec<u8>, String> {
    let bundled = bundled_bytes()?;
    let pack = GamePack::<EntityCatalog>::from_bytes(&bundled)
        .map_err(|error| format!("资料包夹具无法读取内置资料包：{error}"))?;
    let meta = DocumentMeta {
        game_version: "7.3".into(),
        source_revision: pack.meta().source_revision.clone(),
        generated_at: pack.meta().generated_at.clone(),
    };
    GamePack::new(meta, pack.into_body())
        .to_bytes()
        .map_err(|error| format!("资料包夹具无法编码：{error}"))
}

struct LiveTransport {
    http: Client,
}

impl Transport for LiveTransport {
    fn get(
        &self,
        url: &str,
        max_bytes: usize,
    ) -> impl Future<Output = Result<Vec<u8>, http::Error>> + Send {
        let url = url.to_owned();
        async move {
            if let Some(response) = fixture_response() {
                return response;
            }
            self.http.get(&url, max_bytes).await
        }
    }
}

#[cfg(test)]
fn test_resource(cache_path: &Path) -> Store<PackFormat> {
    Store::new(ResourceConfig {
        cache_path,
        url: &data_url(),
        bundled: BUNDLED,
        labels: LABELS,
        ttl_secs: CACHE_TTL_SECS,
        max_bytes: MAX_DOCUMENT_BYTES,
    })
}

#[cfg(test)]
pub(crate) fn write_cache(path: &Path, fetched_at: u64, document: &str) -> Result<(), String> {
    test_resource(path)
        .seed_cache(fetched_at, document.as_bytes())
        .map_err(|error| error.to_string())
}

#[cfg(test)]
pub(crate) fn read_cache(path: &Path) -> Result<Option<(u64, Arc<Data>)>, String> {
    match test_resource(path).read_cache() {
        Ok(Some(cached)) => Ok(Some((cached.fetched_at, cached.data))),
        Ok(None) => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}
