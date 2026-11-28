use super::{
    DirectoryChoice, LauncherEnvironment, SIDEBAR_COLLAPSED_WIDTH, SIDEBAR_EXPANDED_WIDTH, launcher,
};
use crate::{
    accounts::{AccountOperation, Authorization, QrSession, QrStatus},
    profile::{Profile, VerifiedAccount},
};
use nsh_core::{
    ApproxTextEngine, Bounds, Core, EventKind, EventPayload, MountBatch, MountItem, NodeId, Points,
    element::Root, prelude::*,
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
};

struct LayoutEnvironment {
    discovered: Vec<PathBuf>,
    saved: Option<PathBuf>,
    uids: Vec<String>,
    plugins_dir: Option<PathBuf>,
    #[cfg(target_os = "windows")]
    database: Option<PathBuf>,
}

impl LauncherEnvironment for LayoutEnvironment {
    #[cfg(target_os = "windows")]
    fn uid_database_path(&self) -> Option<Result<PathBuf, String>> {
        self.database.clone().map(Ok)
    }

    fn plugins_root(&self) -> Option<PathBuf> {
        self.plugins_dir.clone()
    }

    fn check_authorization(&self, _account_id: String) -> AccountOperation<bool> {
        Box::pin(async { Ok(false) })
    }

    fn create_qr(&self) -> AccountOperation<QrSession> {
        Box::pin(async { Err("unused".into()) })
    }

    fn poll_qr(&self, _qr: QrSession) -> AccountOperation<QrStatus> {
        Box::pin(async { Ok(QrStatus::Waiting) })
    }

    fn load_profile(&self) -> Result<Profile, String> {
        Ok(Profile {
            active_uid: self.uids.first().cloned(),
            uids: self.uids.clone(),
            account: None,
        })
    }

    fn select_uid(&self, _uid: &str, _create: bool) -> Result<Profile, String> {
        self.load_profile()
    }

    fn delete_uid_history(&self, _uid: &str) -> Result<Profile, String> {
        self.load_profile()
    }

    fn verify_uid(&self, _authorization: Authorization) -> AccountOperation<String> {
        Box::pin(async { Err("unused".into()) })
    }

    fn save_authorization(
        &self,
        _authorization: Authorization,
        _uid: &str,
        _expected: Option<&VerifiedAccount>,
    ) -> Result<Profile, String> {
        self.load_profile()
    }

    fn remove_authorization(&self, _account: &VerifiedAccount) -> Result<Profile, String> {
        self.load_profile()
    }

    fn discover(&self) -> Result<Vec<PathBuf>, String> {
        Ok(self.discovered.clone())
    }

    fn load_default(&self) -> Result<Option<PathBuf>, String> {
        Ok(self.saved.clone())
    }

    fn save_default(&self, _directory: &Path) -> Result<(), String> {
        Ok(())
    }

    fn validate(&self, directory: &Path) -> Result<PathBuf, String> {
        Ok(directory.to_path_buf())
    }

    fn launch(&self, _directory: &Path) -> Result<(), String> {
        Ok(())
    }

    fn choose_directory(&self) -> DirectoryChoice {
        Box::pin(async { Ok(None) })
    }
}

#[derive(Clone, PartialEq, Props)]
struct TestLauncherProps {
    discovered: Prop<Vec<String>>,
    saved: Prop<Option<String>>,
    uids: Prop<Vec<String>>,
    database: Prop<Option<String>>,
    plugins_dir: Prop<Option<String>>,
}

#[component]
fn TestLauncher(props: TestLauncherProps) -> impl IntoElement {
    launcher(Rc::new(LayoutEnvironment {
        discovered: props
            .discovered
            .get_untracked()
            .into_iter()
            .map(PathBuf::from)
            .collect(),
        saved: props.saved.get_untracked().map(PathBuf::from),
        uids: props.uids.get_untracked(),
        plugins_dir: props.plugins_dir.get_untracked().map(PathBuf::from),
        #[cfg(target_os = "windows")]
        database: props.database.get_untracked().map(PathBuf::from),
    }))
}

const SHARED_TEST_IDS: &[&str] = &["launcher-page-title"];

struct LayoutHarness {
    core: Core<ApproxTextEngine>,
    node_test_ids: HashMap<NodeId, String>,
    ids: HashMap<String, NodeId>,
    frames: HashMap<NodeId, Bounds<Points>>,
}

impl LayoutHarness {
    fn open(
        width: f32,
        height: f32,
        discovered: Vec<PathBuf>,
        saved: Option<PathBuf>,
        uids: Vec<String>,
    ) -> Self {
        Self::open_with_database(width, height, discovered, saved, uids, None)
    }

    fn open_with_database(
        width: f32,
        height: f32,
        discovered: Vec<PathBuf>,
        saved: Option<PathBuf>,
        uids: Vec<String>,
        database: Option<PathBuf>,
    ) -> Self {
        #[cfg(not(target_os = "windows"))]
        let _ = database;
        Self::open_with(
            width,
            height,
            LayoutEnvironment {
                discovered,
                saved,
                uids,
                plugins_dir: None,
                #[cfg(target_os = "windows")]
                database,
            },
        )
    }

    fn open_with_plugins(width: f32, height: f32, plugins_dir: Option<PathBuf>) -> Self {
        Self::open_with(
            width,
            height,
            LayoutEnvironment {
                discovered: Vec::new(),
                saved: None,
                uids: Vec::new(),
                plugins_dir,
                #[cfg(target_os = "windows")]
                database: None,
            },
        )
    }

    fn open_with(width: f32, height: f32, environment: LayoutEnvironment) -> Self {
        let discovered: Vec<String> = environment
            .discovered
            .into_iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        let saved = environment
            .saved
            .map(|path| path.to_string_lossy().into_owned());
        #[cfg(target_os = "windows")]
        let database = environment
            .database
            .map(|path| path.to_string_lossy().into_owned());
        #[cfg(not(target_os = "windows"))]
        let database: Option<String> = None;
        let plugins_dir = environment
            .plugins_dir
            .map(|path| path.to_string_lossy().into_owned());
        let uids = environment.uids;
        let mut core = Core::new(ApproxTextEngine, size(px(width), px(height)));
        core.mount_root(&Root::new::<TestLauncher>(move || TestLauncherProps {
            discovered: Prop::new(discovered.clone()),
            saved: Prop::new(saved.clone()),
            uids: Prop::new(uids.clone()),
            database: Prop::new(database.clone()),
            plugins_dir: Prop::new(plugins_dir.clone()),
        }));
        let mut harness = Self {
            core,
            node_test_ids: HashMap::new(),
            ids: HashMap::new(),
            frames: HashMap::new(),
        };
        harness.sync();
        harness
    }

    fn sync(&mut self) {
        if let Some(batch) = self.core.commit() {
            self.record(batch);
        }
    }

    fn record(&mut self, batch: MountBatch) {
        for item in batch.items {
            match item {
                MountItem::ViewProps { id, props } => {
                    if let Some(test_id) = props.test_id {
                        self.node_test_ids.insert(id, test_id.to_string());
                    }
                }
                MountItem::Frame { id, frame } => {
                    self.frames.insert(id, frame);
                }
                MountItem::Delete { id } => {
                    self.frames.remove(&id);
                    self.node_test_ids.remove(&id);
                }
                _ => {}
            }
        }
        self.ids.clear();
        for (&id, test_id) in &self.node_test_ids {
            if let Some(previous) = self.ids.insert(test_id.clone(), id)
                && previous != id
                && !SHARED_TEST_IDS.contains(&test_id.as_str())
            {
                panic!("duplicate mounted test_id {test_id:?} on nodes {previous:?} and {id:?}");
            }
        }
    }

    fn press(&mut self, test_id: &str) {
        let Some(&id) = self.ids.get(test_id) else {
            panic!("missing node for test_id {test_id}");
        };
        assert!(
            self.core
                .component_event(id, EventKind::Press, &EventPayload::None),
            "node {test_id} did not handle press"
        );
        self.sync();
    }

    fn set_viewport(&mut self, width: f32, height: f32) {
        self.core.set_viewport(size(px(width), px(height)));
        self.sync();
    }

    fn frame(&self, test_id: &str) -> Bounds<Points> {
        let Some(&id) = self.ids.get(test_id) else {
            panic!("missing node for test_id {test_id}");
        };
        let Some(&frame) = self.frames.get(&id) else {
            panic!("missing frame for test_id {test_id}");
        };
        frame
    }
}

#[test]
fn sidebar_toggles_between_212_and_72_px_and_widens_content() {
    let mut app = LayoutHarness::open(
        1040.0,
        720.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        Vec::new(),
    );

    let expanded_sidebar = app.frame("launcher-sidebar");
    let expanded_content = app.frame("launcher-content");
    let expanded_settings = app.frame("launcher-sidebar-bottom");
    let expanded_home = app.frame("nav-home");

    assert!((expanded_sidebar.size.width.0 - SIDEBAR_EXPANDED_WIDTH).abs() < 0.5);
    assert!((expanded_content.size.width.0 - (1040.0 - SIDEBAR_EXPANDED_WIDTH - 1.0)).abs() < 0.5);
    assert!(expanded_settings.origin.y.0 > expanded_home.origin.y.0);

    app.press("launcher-sidebar-toggle");

    let collapsed_sidebar = app.frame("launcher-sidebar");
    let collapsed_content = app.frame("launcher-content");
    let collapsed_settings = app.frame("launcher-sidebar-bottom");

    assert!((collapsed_sidebar.size.width.0 - SIDEBAR_COLLAPSED_WIDTH).abs() < 0.5);
    assert!(
        (collapsed_content.size.width.0 - (1040.0 - SIDEBAR_COLLAPSED_WIDTH - 1.0)).abs() < 0.5
    );
    assert!(
        (collapsed_content.size.width.0
            - expanded_content.size.width.0
            - (SIDEBAR_EXPANDED_WIDTH - SIDEBAR_COLLAPSED_WIDTH))
            .abs()
            < 0.5
    );
    assert!(collapsed_settings.size.height.0 > 0.0);
    assert!(collapsed_settings.origin.y.0 > 500.0);
}

#[test]
fn narrow_window_crops_home_landscape_first_and_keeps_ordinary_launch_usable() {
    let mut app = LayoutHarness::open(
        1040.0,
        720.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        Vec::new(),
    );
    let wide_copy = app.frame("launcher-home-copy");
    let wide_landscape = app.frame("launcher-home-landscape");
    assert!(wide_landscape.size.width.0 > 400.0);
    assert!(wide_copy.size.width.0 >= 236.0);

    app.set_viewport(520.0, 640.0);
    let narrow_copy = app.frame("launcher-home-copy");
    let narrow_landscape = app.frame("launcher-home-landscape");
    let launch_button = app.frame("launcher-ordinary-launch");
    assert!(narrow_landscape.size.width.0 < 80.0);
    assert!(narrow_copy.size.width.0 >= 236.0);
    assert!(launch_button.size.width.0 > 0.0);
    assert!(launch_button.size.height.0 > 0.0);
    assert!(
        launch_button.origin.x.0 + launch_button.size.width.0 <= narrow_copy.size.width.0 + 1.0
    );

    app.set_viewport(420.0, 640.0);
    let tight_copy = app.frame("launcher-home-copy");
    let tight_landscape = app.frame("launcher-home-landscape");
    let tight_launch = app.frame("launcher-ordinary-launch");
    assert!(tight_landscape.size.width.0 <= 1.0);
    assert!(tight_copy.size.width.0 > 150.0);
    assert!(tight_launch.size.width.0 > 0.0);
    assert!(tight_launch.origin.x.0 + tight_launch.size.width.0 <= tight_copy.size.width.0 + 1.0);
}

#[test]
fn narrow_window_wraps_long_directory_path_without_horizontal_overflow() {
    let long_path = PathBuf::from(
        r"D:\Games\原神中文目录\GenshinImpactInstallationWithALongFolderName\Genshin Impact Game",
    );
    let app = LayoutHarness::open(520.0, 640.0, vec![long_path], None, Vec::new());

    let copy = app.frame("launcher-home-copy");
    let path_frame = app.frame("launcher-home-candidate-path");

    assert!(path_frame.size.width.0 > 0.0);
    assert!(path_frame.size.width.0 <= copy.size.width.0 + 1.0);
    assert!(path_frame.size.height.0 > 28.0);
}

#[cfg(target_os = "windows")]
#[test]
fn data_pages_reflow_controls_when_window_narrows() -> Result<(), String> {
    let temp = std::env::temp_dir().join(format!(
        "genshin-go-layout-{}-{}.sqlite3",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos())
    ));
    crate::account_store::select_uid(&temp, "100000001", true)?;
    let mut app = LayoutHarness::open_with_database(
        1040.0,
        720.0,
        Vec::new(),
        None,
        vec!["100000001".to_owned()],
        Some(temp.clone()),
    );
    app.press("nav-achievements");

    let wide_row = app.frame("achievement-row-80001");
    let wide_content = app.frame("launcher-content");
    assert!(wide_row.size.width.0 > 0.0);
    assert!(wide_row.size.width.0 <= wide_content.size.width.0 + 1.0);

    app.set_viewport(480.0, 640.0);
    let narrow_row = app.frame("achievement-row-80001");
    let narrow_content = app.frame("launcher-content");
    assert!(narrow_row.size.width.0 <= narrow_content.size.width.0 + 1.0);
    assert!(
        narrow_row.size.height.0 > wide_row.size.height.0,
        "expected achievement row to wrap at narrow width (wide={}, narrow={})",
        wide_row.size.height.0,
        narrow_row.size.height.0
    );

    let _ = std::fs::remove_file(&temp);
    let _ = std::fs::remove_file(temp.with_extension("sqlite3-wal"));
    let _ = std::fs::remove_file(temp.with_extension("sqlite3-shm"));
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn wish_overview_displays_pools_side_by_side_and_reflows_when_narrow() -> Result<(), String> {
    let temp = std::env::temp_dir().join(format!(
        "genshin-go-wish-layout-{}-{}.sqlite3",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos())
    ));
    crate::account_store::select_uid(&temp, "100000001", true)?;
    let wishes: Vec<crate::wishes::archive::Wish> = serde_json::from_str(
        r#"[
            {"id":"1","time":"2025-10-09 08:00:00","item_id":"10000002","name":"神里绫华","gacha_type":"301","uigf_gacha_type":"301","rank_type":"5","item_type":"角色"},
            {"id":"2","time":"2025-10-09 08:01:00","item_id":"11401","name":"西风剑","gacha_type":"302","uigf_gacha_type":"302","rank_type":"4","item_type":"武器"},
            {"id":"3","time":"2025-10-09 08:02:00","item_id":"10000021","name":"安柏","gacha_type":"200","uigf_gacha_type":"200","rank_type":"4","item_type":"角色"}
        ]"#,
    )
    .map_err(|error| error.to_string())?;
    let db = crate::account_store::open(&temp)?;
    let plan = crate::wishes::store::plan("100000001", &wishes, &[]);
    crate::wishes::store::insert(&db, &plan)?;
    drop(db);

    let mut app = LayoutHarness::open_with_database(
        1040.0,
        720.0,
        Vec::new(),
        None,
        vec!["100000001".to_owned()],
        Some(temp.clone()),
    );
    app.press("nav-wishes");

    let character = app.frame("wish-pool-character");
    let weapon = app.frame("wish-pool-weapon");
    let standard = app.frame("wish-pool-standard");
    assert!(character.size.width.0 > 0.0 && character.size.height.0 > 0.0);
    assert!(weapon.size.width.0 > 0.0 && weapon.size.height.0 > 0.0);
    assert!(standard.size.width.0 > 0.0 && standard.size.height.0 > 0.0);
    assert!(
        weapon.origin.x.0 > character.origin.x.0
            && standard.origin.x.0 > weapon.origin.x.0
            && (weapon.origin.y.0 - character.origin.y.0).abs() < 1.0
            && (standard.origin.y.0 - character.origin.y.0).abs() < 1.0,
        "expected side-by-side pool cards at 1040x720: character={character:?}, weapon={weapon:?}, standard={standard:?}"
    );

    app.set_viewport(480.0, 640.0);
    let content = app.frame("launcher-content");
    let narrow_char = app.frame("wish-pool-character");
    let narrow_weapon = app.frame("wish-pool-weapon");
    let narrow_standard = app.frame("wish-pool-standard");
    assert!(narrow_char.size.width.0 <= content.size.width.0 + 1.0);
    assert!(narrow_weapon.size.width.0 <= content.size.width.0 + 1.0);
    assert!(narrow_standard.size.width.0 <= content.size.width.0 + 1.0);
    assert!(
        narrow_weapon.origin.y.0 > narrow_char.origin.y.0
            && narrow_standard.origin.y.0 > narrow_weapon.origin.y.0,
        "expected vertical reflow at 480x640: character={narrow_char:?}, weapon={narrow_weapon:?}, standard={narrow_standard:?}"
    );

    let _ = std::fs::remove_file(&temp);
    let _ = std::fs::remove_file(temp.with_extension("sqlite3-wal"));
    let _ = std::fs::remove_file(temp.with_extension("sqlite3-shm"));
    Ok(())
}

fn assert_setting_grid(app: &LayoutHarness, label: &str) {
    let content = app.frame("launcher-content");
    let panel = app.frame("plugin-settings-panel-AlphaTool");
    assert!(
        panel.size.width.0 > 0.0
            && panel.size.height.0 > 0.0
            && panel.size.width.0 <= content.size.width.0 + 1.0,
        "{label}: settings panel overflows: panel={panel:?}, content={content:?}"
    );
    let frames: Vec<Bounds<Points>> = (0..4)
        .map(|index| app.frame(&format!("plugin-setting-AlphaTool-{index}")))
        .collect();
    for (index, frame) in frames.iter().enumerate() {
        assert!(
            frame.size.width.0 > 0.0 && frame.size.height.0 > 0.0,
            "{label}: setting cell {index} has no bounds: {frame:?}"
        );
        assert!(
            frame.origin.x.0 >= panel.origin.x.0 - 1.0
                && frame.origin.x.0 + frame.size.width.0
                    <= panel.origin.x.0 + panel.size.width.0 + 1.0,
            "{label}: setting cell {index} overflows the panel: frame={frame:?}, panel={panel:?}"
        );
    }
    for (index, first) in frames.iter().enumerate() {
        for second in &frames[index + 1..] {
            let apart_x = first.origin.x.0 + first.size.width.0 <= second.origin.x.0 + 1.0
                || second.origin.x.0 + second.size.width.0 <= first.origin.x.0 + 1.0;
            let apart_y = first.origin.y.0 + first.size.height.0 <= second.origin.y.0 + 1.0
                || second.origin.y.0 + second.size.height.0 <= first.origin.y.0 + 1.0;
            assert!(
                apart_x || apart_y,
                "{label}: setting cells overlap: first={first:?}, second={second:?}"
            );
        }
    }
    if panel.size.width.0 >= 2.0 * 320.0 + 8.0 + 20.0 {
        assert!(
            (frames[0].origin.y.0 - frames[1].origin.y.0).abs() < 1.0,
            "{label}: expected a wide settings grid to place the first two settings side by side: {:?} / {:?}",
            frames[0],
            frames[1]
        );
    }
}

fn assert_plugin_controls_match_design(app: &LayoutHarness, label: &str) {
    let get = app.frame("plugins-get");
    let folder = app.frame("plugins-open-folder");
    assert!(
        get.origin.x.0 < folder.origin.x.0
            && (get.origin.y.0 - folder.origin.y.0).abs() < 1.0
            && (get.size.height.0 - 36.0).abs() < 1.0
            && (folder.size.height.0 - 36.0).abs() < 1.0,
        "{label}: expected the primary 获取插件 button before 打开文件夹: get={get:?}, folder={folder:?}"
    );

    let settings = app.frame("plugin-settings-toggle-AlphaTool");
    let delete = app.frame("plugin-delete-AlphaTool");
    assert!(
        settings.origin.x.0 < delete.origin.x.0
            && (settings.origin.y.0 - delete.origin.y.0).abs() < 1.0
            && (settings.size.height.0 - 32.0).abs() < 1.0
            && (delete.size.height.0 - 32.0).abs() < 1.0,
        "{label}: expected 插件设置 before 删除 at 32px: settings={settings:?}, delete={delete:?}"
    );

    let cell = app.frame("plugin-setting-AlphaTool-0");
    let numeric = app.frame("plugin-setting-input-AlphaTool-0");
    let boolean = app.frame("plugin-setting-switch-AlphaTool-1");
    let enum_field = app.frame("plugin-setting-select-AlphaTool-3");
    assert!(
        (cell.size.height.0 - 36.0).abs() < 1.0,
        "{label}: expected 36px setting rows: cell={cell:?}"
    );
    assert!(
        (numeric.size.width.0 - 68.0).abs() < 1.0 && (numeric.size.height.0 - 26.0).abs() < 1.0,
        "{label}: expected a 68x26 numeric field: field={numeric:?}"
    );
    assert!(
        (boolean.size.width.0 - 36.0).abs() < 1.0 && (boolean.size.height.0 - 20.0).abs() < 1.0,
        "{label}: expected a 36x20 setting switch: switch={boolean:?}"
    );
    assert!(
        (enum_field.size.width.0 - 84.0).abs() < 1.0
            && (enum_field.size.height.0 - 26.0).abs() < 1.0,
        "{label}: expected an 84x26 enum field: field={enum_field:?}"
    );
}

fn assert_three_setting_columns(app: &LayoutHarness, label: &str) {
    let frames: Vec<Bounds<Points>> = (0..4)
        .map(|index| app.frame(&format!("plugin-setting-AlphaTool-{index}")))
        .collect();
    assert!(
        (frames[0].origin.y.0 - frames[1].origin.y.0).abs() < 1.0
            && (frames[1].origin.y.0 - frames[2].origin.y.0).abs() < 1.0,
        "{label}: expected the first three settings on one row: {:?} / {:?} / {:?}",
        frames[0],
        frames[1],
        frames[2]
    );
    assert!(
        frames[3].origin.y.0 >= frames[0].origin.y.0 + frames[0].size.height.0 - 1.0,
        "{label}: expected the fourth setting on the next row: {:?} / {:?}",
        frames[0],
        frames[3]
    );
}

fn assert_plugin_nodes_fit_content(app: &LayoutHarness, ids: &[&str]) {
    let content = app.frame("launcher-content");
    for test_id in ids {
        let frame = app.frame(test_id);
        assert!(
            frame.size.width.0 > 0.0 && frame.size.height.0 > 0.0,
            "expected positive bounds for {test_id}: {frame:?}"
        );
        assert!(
            frame.origin.x.0 >= -1.0 && frame.size.width.0 <= content.size.width.0 + 1.0,
            "{test_id} overflows content bounds: frame={frame:?}, content={content:?}"
        );
    }
}

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn seed_layout_plugins(plugins_dir: &Path) -> Result<(), String> {
    let alpha = plugins_dir.join("AlphaTool");
    let zed = plugins_dir.join("ZedPlugin");
    std::fs::create_dir_all(&alpha).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&zed).map_err(|e| e.to_string())?;
    std::fs::write(
        alpha.join("config.ini"),
        concat!(
            "[General]\r\n",
            "Version=2.0\r\n",
            "[Fps]\r\n",
            "Name=帧率上限\r\n",
            "Type=int\r\n",
            "Value=60\r\n",
            "[Boost]\r\n",
            "Name=性能模式\r\n",
            "Type=bool\r\n",
            "Value=1\r\n",
            "[Rate]\r\n",
            "Name=渲染倍率\r\n",
            "Type=float\r\n",
            "Value=1.5\r\n",
            "[Mode]\r\n",
            "Name=运行模式\r\n",
            "Type=enum\r\n",
            "Options=[{\"Value\":\"fast\",\"Label\":\"极速\"},{\"Value\":\"stable\",\"Label\":\"稳定\"}]\r\n",
            "Value=fast\r\n",
        ),
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(alpha.join("alpha.dll"), b"a").map_err(|e| e.to_string())?;
    std::fs::write(
        zed.join("Config.ini"),
        "[general]\r\nName=主界面UI自定义\r\nVersion=v1.2.0\r\nDeveloper=风间千雪\r\nDescription=隐藏界面元素\r\nFile=entry.dll\r\n",
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(zed.join("entry.dll"), b"z").map_err(|e| e.to_string())
}

#[test]
fn plugins_page_layout_works_across_states_sidebars_and_themes() -> Result<(), String> {
    static LAYOUT_TEST_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = LAYOUT_TEST_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = TempDirGuard(std::env::temp_dir().join(format!(
        "genshin-go-layout-plugins-{}-{}-{seq}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    )));
    let plugins_dir = root.0.join("Plugins");
    seed_layout_plugins(&plugins_dir)?;

    let mut app = LayoutHarness::open_with_plugins(1040.0, 720.0, Some(plugins_dir));
    app.press("nav-plugins");

    // OFF state hides management area.
    assert!(!app.ids.contains_key("plugins-management-area"));
    assert_plugin_nodes_fit_content(&app, &["plugins-risk-card", "plugins-injection-switch"]);

    // Confirm modal opens with positive bounds.
    app.press("plugins-injection-switch");
    let dialog_card = app.frame("plugins-confirm-card");
    let cancel_btn = app.frame("plugins-confirm-cancel");
    let accept_btn = app.frame("plugins-confirm-accept");
    assert!(
        dialog_card.size.width.0 > 0.0
            && dialog_card.size.height.0 > 0.0
            && cancel_btn.size.width.0 > 0.0
            && accept_btn.size.width.0 > 0.0,
        "expected positive dialog bounds: card={dialog_card:?}, cancel={cancel_btn:?}, accept={accept_btn:?}"
    );

    // Confirming enables management area and plugin cards across sidebar/viewport/theme changes.
    app.press("plugins-confirm-accept");
    app.press("plugin-settings-toggle-AlphaTool");
    let on_ids = [
        "plugins-risk-card",
        "plugins-injection-switch",
        "plugins-management-area",
        "plugins-toolbar",
        "plugins-open-folder",
        "plugins-get",
        "plugin-card-AlphaTool",
        "plugin-delete-AlphaTool",
        "plugin-settings-toggle-AlphaTool",
        "plugin-settings-panel-AlphaTool",
        "plugin-toggle-AlphaTool",
        "plugin-card-ZedPlugin",
        "plugin-delete-ZedPlugin",
        "plugin-toggle-ZedPlugin",
    ];
    let assert_non_overlapping = |app: &LayoutHarness, label: &str| {
        assert_plugin_nodes_fit_content(app, &on_ids);
        assert_setting_grid(app, label);
        let alpha_card = app.frame("plugin-card-AlphaTool");
        let zed_card = app.frame("plugin-card-ZedPlugin");
        assert!(
            zed_card.origin.y.0 >= alpha_card.origin.y.0 + alpha_card.size.height.0 - 1.0,
            "{label}: plugin cards overlapped: alpha={alpha_card:?}, zed={zed_card:?}"
        );
    };
    assert_non_overlapping(&app, "expanded 1040x720");
    assert_plugin_controls_match_design(&app, "expanded 1040x720");

    app.set_viewport(1320.0, 870.0);
    assert_non_overlapping(&app, "expanded 1320x870");
    assert_three_setting_columns(&app, "expanded 1320x870");
    app.set_viewport(1040.0, 720.0);

    app.press("launcher-sidebar-toggle");
    assert_non_overlapping(&app, "collapsed 1040x720");

    app.set_viewport(520.0, 640.0);
    assert_non_overlapping(&app, "narrow 520x640");

    app.press("plugin-setting-select-AlphaTool-3");
    let options = app.frame("plugin-setting-option-AlphaTool-3-1");
    let content = app.frame("launcher-content");
    assert!(
        options.size.width.0 > 0.0
            && options.origin.x.0 >= -1.0
            && options.size.width.0 <= content.size.width.0 + 1.0,
        "narrow 520x640: enum options overflow: options={options:?}, content={content:?}"
    );
    app.press("plugin-setting-option-AlphaTool-3-1");
    assert_non_overlapping(&app, "narrow 520x640 enum selected");

    app.press("launcher-theme-toggle");
    assert_non_overlapping(&app, "dark theme 520x640");

    Ok(())
}

#[test]
fn home_launch_button_shows_injection_state_without_overflow_across_viewports_and_themes()
-> Result<(), String> {
    static HOME_PLUGIN_LAYOUT_COUNTER: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    let seq = HOME_PLUGIN_LAYOUT_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = TempDirGuard(std::env::temp_dir().join(format!(
        "genshin-go-layout-home-plugins-{}-{}-{seq}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    )));
    let plugins_dir = root.0.join("Plugins");
    seed_layout_plugins(&plugins_dir)?;
    std::fs::write(
        root.0.join("plugins-state.json"),
        r#"{"version":1,"injection_enabled":true,"plugins":{}}"#,
    )
    .map_err(|e| e.to_string())?;

    let mut app = LayoutHarness::open_with(
        1040.0,
        720.0,
        LayoutEnvironment {
            discovered: Vec::new(),
            saved: Some(PathBuf::from(r"D:\Genshin")),
            uids: Vec::new(),
            plugins_dir: Some(plugins_dir),
            #[cfg(target_os = "windows")]
            database: None,
        },
    );

    let assert_home_button_fits = |app: &LayoutHarness, label: &str| {
        let copy = app.frame("launcher-home-copy");
        let launch_btn = app.frame("launcher-ordinary-launch");
        let landscape = app.frame("launcher-home-landscape");
        assert!(
            launch_btn.size.width.0 > 0.0 && launch_btn.size.height.0 > 0.0,
            "{label}: expected positive home launch button bounds: {launch_btn:?}"
        );
        assert!(
            launch_btn.origin.x.0 >= copy.origin.x.0 - 1.0
                && launch_btn.origin.x.0 + launch_btn.size.width.0
                    <= copy.origin.x.0 + copy.size.width.0 + 1.0
                && launch_btn.origin.y.0 + launch_btn.size.height.0
                    <= copy.origin.y.0 + copy.size.height.0 + 1.0,
            "{label}: launch button overflows home copy: btn={launch_btn:?}, copy={copy:?}"
        );
        assert!(
            landscape.size.width.0 <= 1.0
                || landscape.origin.x.0 >= copy.origin.x.0 + copy.size.width.0 - 1.0,
            "{label}: copy overlaps landscape: copy={copy:?}, landscape={landscape:?}"
        );
    };

    assert_home_button_fits(&app, "expanded 1040x720");
    app.press("launcher-sidebar-toggle");
    assert_home_button_fits(&app, "collapsed 1040x720");
    app.set_viewport(520.0, 640.0);
    assert_home_button_fits(&app, "collapsed 520x640");
    app.press("launcher-theme-toggle");
    assert_home_button_fits(&app, "dark 520x640");
    app.set_viewport(420.0, 640.0);
    assert_home_button_fits(&app, "tight 420x640");

    app.press("nav-plugins");
    app.press("plugin-toggle-AlphaTool");
    app.press("plugin-toggle-ZedPlugin");
    app.press("nav-home");
    assert_home_button_fits(&app, "fallback normal label 420x640");

    Ok(())
}

#[test]
fn mounted_pages_keep_unique_test_ids() {
    let mut app = LayoutHarness::open(
        1040.0,
        720.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        vec!["100000001".to_owned()],
    );
    for nav_id in [
        "nav-game",
        "nav-community",
        "nav-profile",
        "nav-wishes",
        "nav-inventory",
        "nav-achievements",
        "nav-plugins",
        "nav-settings",
        "nav-home",
    ] {
        app.press(nav_id);
    }
}
