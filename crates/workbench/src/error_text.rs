//! Player-facing notice and error helpers shared by workbench pages.

use genshin_go_ui::components::{alert_banner, alert_banner_with_id};
use genshin_go_ui::tokens::Tone;
use nsh_core::prelude::*;

pub(crate) use genshin_go_core::player_error::{io, json, local_db};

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

    /// Returns the player-facing copy carried by this notice.
    pub(crate) fn message(&self) -> &str {
        &self.text
    }

    /// Returns the semantic tone carried by this notice.
    pub(crate) const fn tone(&self) -> Tone {
        self.tone
    }

    /// Projects this notice to the typed TSX bridge shape.
    pub(crate) fn snapshot(&self) -> NoticeSnapshot {
        NoticeSnapshot {
            tone: tone_key(self.tone).to_owned(),
            message: self.text.clone(),
        }
    }
}

/// Player-facing notice crossing to the TSX workbench pages.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct NoticeSnapshot {
    /// Semantic tone: `neutral`, `accent`, `warning` or `danger`.
    pub tone: String,
    /// Player-facing message shown in an alert banner.
    pub message: String,
}

/// Maps a semantic notice tone to its TSX tone key.
pub(crate) const fn tone_key(tone: Tone) -> &'static str {
    match tone {
        Tone::Neutral => "neutral",
        Tone::Accent => "accent",
        Tone::Warning => "warning",
        Tone::Danger => "danger",
    }
}

/// Renders a [`Notice`] through the shared alert banner primitive.
pub(crate) fn notice_banner(notice: &Notice) -> View {
    alert_banner(notice.tone, notice.text.clone())
}

/// Renders a [`Notice`] with an explicit test identifier.
pub(crate) fn notice_banner_with_id(test_id: &'static str, notice: &Notice) -> View {
    alert_banner_with_id(test_id, notice.tone, notice.text.clone())
}

/// Renders an optional structured notice through the shared alert banner.
pub(crate) fn status_notice(message: Signal<Option<Notice>>) -> impl IntoElement {
    dynamic(move || message.get().as_ref().map(notice_banner))
}

/// Renders an optional structured notice inside a stable test identifier wrapper.
pub(crate) fn status_notice_with_id(
    test_id: &'static str,
    message: Signal<Option<Notice>>,
) -> impl IntoElement {
    dynamic(move || {
        let banner = message.get().as_ref().map(notice_banner);
        view().test_id(test_id).child(banner)
    })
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
    fn sanitize_keeps_player_copy_and_hides_technical_tails() {
        assert_eq!(sanitize("加载失败：connection reset"), "加载失败。");
        assert_eq!(sanitize("导出失败：HTTP 500"), "导出失败。");
        assert_eq!(sanitize("祈愿记录格式无效"), "祈愿记录格式无效");
    }

    #[test]
    fn notice_constructors_carry_explicit_tones() {
        assert_eq!(Notice::info("正在检查更新").tone, Tone::Neutral);
        assert_eq!(Notice::success("已保存设置").tone, Tone::Accent);
        assert_eq!(Notice::warning("更新未完成").tone, Tone::Warning);
        assert_eq!(Notice::danger("更新未完成").tone, Tone::Danger);
    }
}
