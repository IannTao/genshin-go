//! Player-facing notice and error helpers shared by workbench pages.

use genshin_go_ui::components::alert_banner;
use genshin_go_ui::tokens::Tone;
use nsh_core::prelude::*;

pub(crate) use genshin_go_core::player_error::{io, json, local_db};

#[cfg(target_os = "windows")]
pub(crate) use genshin_go_core::player_error::reqwest;

/// One page-level status message paired with its semantic tone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Notice {
    text: String,
    tone: Tone,
}

impl Notice {
    fn new(text: impl Into<String>, tone: Tone) -> Self {
        Self {
            text: text.into(),
            tone,
        }
    }

    /// Builds a neutral progress or result notice.
    pub(crate) fn info(text: impl Into<String>) -> Self {
        Self::new(text, Tone::Neutral)
    }

    /// Builds a successful completion notice.
    pub(crate) fn success(text: impl Into<String>) -> Self {
        Self::new(text, Tone::Accent)
    }

    /// Builds a non-blocking warning notice.
    pub(crate) fn warning(text: impl Into<String>) -> Self {
        Self::new(text, Tone::Warning)
    }

    /// Builds a failure notice rendered on the danger banner.
    pub(crate) fn danger(text: impl Into<String>) -> Self {
        Self::new(text, Tone::Danger)
    }
}

/// Renders a [`Notice`] through the shared alert banner primitive.
pub(crate) fn notice_banner(notice: &Notice) -> View {
    alert_banner(notice.tone, notice.text.clone())
}

/// Wraps a message with the danger tone and redacts local-storage internals.
pub(crate) fn danger(message: impl AsRef<str>) -> Notice {
    Notice::danger(sanitize(message.as_ref()))
}

/// Removes technical error tails that should stay in the log.
pub(crate) fn sanitize(message: &str) -> String {
    const TECHNICAL_MARKERS: [&str; 18] = [
        "os error",
        "HTTP",
        "http",
        "SQLite",
        "sqlite",
        "rusqlite",
        "connection",
        "timed out",
        "timeout",
        "certificate",
        "failed to",
        "cannot ",
        "No such",
        "0x",
        "Invalid",
        "invalid type",
        "missing field",
        "line ",
    ];
    let message = local_db(message);
    if let Some((prefix, detail)) = message.rsplit_once('：')
        && TECHNICAL_MARKERS
            .iter()
            .any(|marker| detail.contains(marker))
    {
        log::warn!("已隐藏技术错误细节：{detail}");
        return format!("{prefix}。");
    }
    message.to_owned()
}

/// Classifies plain status copy that predates structured notices.
fn tone_for_message(text: &str) -> Tone {
    const DANGER_MARKERS: [&str; 12] = [
        "失败",
        "错误",
        "无法",
        "未保存",
        "异常",
        "不可用",
        "损坏",
        "超时",
        "拒绝",
        "占用",
        "未完成",
        "未修改",
    ];
    if DANGER_MARKERS.iter().any(|marker| text.contains(marker)) {
        Tone::Danger
    } else if text.starts_with('已') || text.contains("成功") || text.contains("完成") {
        Tone::Accent
    } else {
        Tone::Neutral
    }
}

/// Renders one plain status string through the shared alert banner primitive.
pub(crate) fn banner_for_text(text: &str) -> View {
    let text = sanitize(text);
    alert_banner(tone_for_message(&text), text)
}

/// Renders one plain status string with an explicit test identifier.
pub(crate) fn banner_for_text_with_id(test_id: &'static str, text: &str) -> View {
    let text = sanitize(text);
    genshin_go_ui::components::alert_banner_with_id(test_id, tone_for_message(&text), text)
}

/// Renders one plain status signal through the shared alert banner primitive.
pub(crate) fn status_banner(message: Signal<String>) -> impl IntoElement {
    dynamic(move || {
        let text = message.get();
        if text.trim().is_empty() {
            return view();
        }
        let text = sanitize(&text);
        alert_banner(tone_for_message(&text), text)
    })
}

/// Renders one plain status signal with an explicit test identifier.
pub(crate) fn status_banner_with_id(
    test_id: &'static str,
    message: Signal<String>,
) -> impl IntoElement {
    dynamic(move || {
        let text = message.get();
        let banner = if text.trim().is_empty() {
            view()
        } else {
            let text = sanitize(&text);
            alert_banner(tone_for_message(&text), text)
        };
        view().test_id(test_id).child(banner)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn danger_hides_technical_tails_and_storage_internals() {
        let notice = danger("导入失败：os error 5");
        assert_eq!(notice.text, "导入失败。");
        assert_eq!(notice.tone, Tone::Danger);

        let locked = danger("本机 SQLite 操作失败：database is locked");
        assert!(locked.text.contains("本机数据读写失败"));
    }

    #[test]
    fn plain_status_copy_keeps_success_and_failure_tones() {
        assert_eq!(tone_for_message("已保存设置"), Tone::Accent);
        assert_eq!(tone_for_message("更新未完成"), Tone::Danger);
        assert_eq!(tone_for_message("正在检查更新"), Tone::Neutral);
    }
}
