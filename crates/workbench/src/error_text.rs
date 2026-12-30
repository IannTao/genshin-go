//! Player-facing notice and error helpers shared by native bridges.

use crate::tone::Tone;
use nsh_core::prelude::*;

pub(crate) use crate::tone::tone_key;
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
            tone: crate::tone::tone_key(self.tone).to_owned(),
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

/// Projects a notice to the untyped JSON shape used by dynamic bridge pages.
pub(crate) fn notice_value(notice: &Notice) -> serde_json::Value {
    let snapshot = notice.snapshot();
    serde_json::json!({
        "tone": snapshot.tone,
        "message": snapshot.message,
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
        return format!("{prefix}：");
    }
    message.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn danger_hides_technical_tails_and_storage_internals() {
        let notice = danger("保存失败：os error 5");
        assert_eq!(notice.text, "保存失败：");
        assert_eq!(notice.tone, Tone::Danger);

        let locked = danger("读取 SQLite 数据失败：database is locked");
        assert!(locked.text.contains("本机数据读写失败"));
    }

    #[test]
    fn sanitize_keeps_player_copy_and_hides_technical_tails() {
        assert_eq!(sanitize("保存失败：connection reset"), "保存失败：");
        assert_eq!(sanitize("保存失败：HTTP 500"), "保存失败：");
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
