//! Packet source seam: packet fixture replay or the elevated capture helper.

use crate::launcher::{CaptureSession, CapturedFrame, DesktopHost};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use serde::Deserialize;
use std::{
    cell::RefCell,
    collections::VecDeque,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

/// Absolute path to a packet fixture used instead of the real helper.
const FIXTURE_ENV: &str = "GENSHIN_GO_CAPTURE_FIXTURE";

#[derive(Deserialize)]
struct FixtureDocument {
    frames: Vec<String>,
}

/// Opens the configured packet source.
///
/// An absolute [`FIXTURE_ENV`] path replays fixture frames without asking for
/// elevation. Otherwise the desktop host starts the elevated helper. Errors are
/// returned to the caller so a normal game launch can continue without capture.
pub(crate) async fn start(desktop: Rc<dyn DesktopHost>) -> Result<CaptureSession, String> {
    start_with(desktop, std::env::var_os(FIXTURE_ENV)).await
}

async fn start_with(
    desktop: Rc<dyn DesktopHost>,
    fixture: Option<OsString>,
) -> Result<CaptureSession, String> {
    match fixture_path(fixture)? {
        Some(path) => fixture_session(&path),
        None => platform_session(desktop).await,
    }
}

fn fixture_path(value: Option<OsString>) -> Result<Option<PathBuf>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let path = PathBuf::from(value);
    if !path.is_absolute() {
        return Err(format!("{FIXTURE_ENV} 必须是绝对路径：{}", path.display()));
    }
    Ok(Some(path))
}

fn fixture_session(path: &Path) -> Result<CaptureSession, String> {
    let bytes = fs::read(path)
        .map_err(|error| format!("无法读取内置抓包夹具 {}：{error}", path.display()))?;
    let document: FixtureDocument =
        serde_json::from_slice(&bytes).map_err(|error| format!("内置抓包夹具格式无效：{error}"))?;
    Ok(session_from_frames(decode_frames(document.frames)?))
}

fn decode_frames(frames: Vec<String>) -> Result<VecDeque<Vec<u8>>, String> {
    frames
        .into_iter()
        .enumerate()
        .map(|(index, frame)| {
            BASE64_STANDARD
                .decode(frame.as_bytes())
                .map_err(|error| format!("内置抓包夹具第 {} 帧不是有效 Base64：{error}", index + 1))
        })
        .collect()
}

fn session_from_frames(frames: VecDeque<Vec<u8>>) -> CaptureSession {
    let frames = Rc::new(RefCell::new(frames));
    CaptureSession::new(
        move || {
            let frame = frames.borrow_mut().pop_front();
            Box::pin(async move { Ok::<_, String>(frame.map(CapturedFrame::new)) })
        },
        || {},
    )
}

#[cfg(target_os = "windows")]
async fn platform_session(desktop: Rc<dyn DesktopHost>) -> Result<CaptureSession, String> {
    desktop.start_capture().await
}

#[cfg(not(target_os = "windows"))]
async fn platform_session(_desktop: Rc<dyn DesktopHost>) -> Result<CaptureSession, String> {
    Err("本期仅支持 Windows 内置抓包".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launcher::CaptureLaunch;
    use std::{cell::Cell, path::PathBuf};

    fn recorded_fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("core")
            .join("src")
            .join("capture")
            .join("testdata")
            .join("login_handshake.json")
    }

    #[test]
    fn requires_the_fixture_variable_to_hold_an_absolute_path() {
        assert_eq!(fixture_path(None), Ok(None));
        assert!(fixture_path(Some("tests/data/capture.json".into())).is_err());
        let absolute = recorded_fixture();
        assert_eq!(
            fixture_path(Some(absolute.clone().into_os_string())),
            Ok(Some(absolute))
        );
    }

    #[tokio::test]
    async fn fixture_source_replays_recorded_frames_in_order() {
        let Ok(session) = fixture_session(&recorded_fixture()) else {
            panic!("fixture session failed");
        };
        let Ok(Some(first)) = session.next_frame().await else {
            panic!("first frame missing");
        };
        let Ok(Some(second)) = session.next_frame().await else {
            panic!("second frame missing");
        };
        assert_ne!(first.bytes(), b"");
        assert_ne!(first, second);
        let Ok(Some(_third)) = session.next_frame().await else {
            panic!("third frame missing");
        };
        assert_eq!(session.next_frame().await, Ok(None));
    }

    #[tokio::test]
    async fn a_fixture_path_bypasses_the_desktop_helper() {
        let host = Rc::new(FakeHost {
            start: RefCell::new(Some(Box::pin(async {
                Err("夹具路径不应启动提权 helper".into())
            }))),
        });
        let Ok(session) = start_with(host.clone(), Some(recorded_fixture().into_os_string())).await
        else {
            panic!("fixture path was rejected");
        };
        assert!(host.start.borrow().is_some());
        let Ok(Some(frame)) = session.next_frame().await else {
            panic!("fixture frame missing");
        };
        assert_ne!(frame.bytes(), b"");
    }

    #[test]
    fn rejects_a_recorded_frame_that_is_not_base64() {
        let Err(error) = decode_frames(vec!["not base64!".into()]) else {
            panic!("invalid fixture frame was accepted");
        };
        assert!(error.contains("第 1 帧"));
    }

    struct FakeHost {
        start: RefCell<Option<CaptureLaunch>>,
    }

    impl DesktopHost for FakeHost {
        fn start_capture(&self) -> CaptureLaunch {
            match self.start.borrow_mut().take() {
                Some(start) => start,
                None => Box::pin(async { Err("重复启动".into()) }),
            }
        }
    }

    #[cfg(target_os = "windows")]
    #[tokio::test]
    async fn surfaces_a_denied_elevation_as_a_non_blocking_failure() {
        let host = Rc::new(FakeHost {
            start: RefCell::new(Some(Box::pin(async {
                Err("已取消内置抓包管理员权限请求".into())
            }))),
        });
        let Err(error) = start_with(host, None).await else {
            panic!("denied elevation was accepted");
        };
        assert_eq!(error, "已取消内置抓包管理员权限请求");
    }

    #[cfg(target_os = "windows")]
    #[tokio::test]
    async fn surfaces_a_helper_that_exits_after_becoming_ready() {
        let host = Rc::new(FakeHost {
            start: RefCell::new(Some(Box::pin(async {
                Ok(CaptureSession::new(
                    || Box::pin(async { Err("内置抓包辅助进程已退出".into()) }),
                    || {},
                ))
            }))),
        });
        let Ok(session) = start_with(host, None).await else {
            panic!("helper session failed");
        };
        let Err(error) = session.next_frame().await else {
            panic!("helper exit was hidden");
        };
        assert_eq!(error, "内置抓包辅助进程已退出");
    }

    #[test]
    fn dropping_a_session_runs_its_cleanup() {
        let closed = Rc::new(Cell::new(false));
        let marker = closed.clone();
        let session = CaptureSession::new(
            || Box::pin(async { Ok::<_, String>(None) }),
            move || marker.set(true),
        );
        drop(session);
        assert!(closed.get());
    }
}
