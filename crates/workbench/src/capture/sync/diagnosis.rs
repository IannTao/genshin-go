//! Reports the most specific stage reached while waiting for one login.
//!
//! The stages move from a listener that never started to captured data that is
//! still incomplete. Each stage has its own guidance so a player can tell
//! whether the problem is traffic, decryption, the login handshake, UID
//! verification, or the remaining data categories.

use super::store::Counts;
use crate::capture::pipeline::Received;

/// Game action needed for the only category that is not pushed automatically.
pub(super) const ACHIEVEMENT_GUIDE: &str = "若成就数据未到齐，请打开一次游戏内成就界面。";

/// Counters and the latest transport error observed during one synchronization.
#[derive(Debug, Default)]
pub(super) struct Diagnosis {
    listening: bool,
    frames: u64,
    decrypted: u64,
    handshake_events: u64,
    uid: Option<u32>,
    received: Received,
    transport_error: Option<String>,
}

/// The most specific diagnostic stage supported by the observed counters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Listening,
    Traffic,
    Decryption,
    Handshake,
    Uid,
    Data,
}

/// Static wording shared by the waiting guidance and the full diagnostic.
struct StageMeta {
    label: &'static str,
    guidance: &'static str,
}

impl Stage {
    const fn meta(self) -> StageMeta {
        match self {
            Self::Listening => StageMeta {
                label: "监听未启动",
                guidance: "正在等待监听就绪。",
            },
            Self::Traffic => StageMeta {
                label: "无流量",
                guidance: "监听已启动，请从启动器进入游戏并完成登录。",
            },
            Self::Decryption => StageMeta {
                label: "未解密",
                guidance: "已收到游戏流量，请确认使用国服官服客户端。",
            },
            Self::Handshake => StageMeta {
                label: "未握手",
                guidance: "已解密游戏流量，请在本次启动后重新登录游戏。",
            },
            Self::Uid => StageMeta {
                label: "UID 未验证",
                guidance: "已捕获登录握手，正在校验本次游戏登录。",
            },
            Self::Data => StageMeta {
                label: "数据未齐",
                guidance: "",
            },
        }
    }
}

impl Diagnosis {
    /// Creates a diagnosis for an already started listener.
    pub(super) fn new(
        frames: u64,
        decrypted: u64,
        handshake_events: u64,
        uid: Option<u32>,
        received: Received,
        transport_error: Option<String>,
    ) -> Self {
        Self {
            listening: true,
            frames,
            decrypted,
            handshake_events,
            uid,
            received,
            transport_error,
        }
    }

    fn stage(&self) -> Stage {
        if !self.listening {
            Stage::Listening
        } else if self.frames == 0 {
            Stage::Traffic
        } else if self.decrypted == 0 {
            Stage::Decryption
        } else if self.handshake_events == 0 {
            Stage::Handshake
        } else if self.uid.is_none() {
            Stage::Uid
        } else {
            Stage::Data
        }
    }

    /// Renders why a listener that never started ended this sync.
    pub(super) fn not_started(error: &str) -> String {
        let diagnosis = Self {
            listening: false,
            transport_error: Some(error.to_owned()),
            ..Self::default()
        };
        log::debug!(
            "内置抓包监听未启动，诊断信息：{}",
            diagnosis.full(Counts::default())
        );
        format!("内置抓包监听未启动：{error}；已改为直接启动游戏，本次不会同步角色与背包数据。")
    }

    /// Renders the guidance for the current stage while the sync is waiting.
    pub(super) fn waiting(&self) -> String {
        let stage = self.stage();
        let meta = stage.meta();
        if stage == Stage::Data {
            return self.data_waiting(meta.label);
        }
        format!("内置抓包{}：{}", meta.label, meta.guidance)
    }

    fn data_waiting(&self, label: &str) -> String {
        let uid = self
            .uid
            .map_or_else(|| "未知".to_owned(), |uid| uid.to_string());
        let pending = pending(self.received_categories());
        if pending.is_empty() {
            return format!("内置抓包{label}：已捕获登录 UID {uid}，正在结束本次同步。");
        }
        let guide = self.achievement_guide();
        if guide.is_empty() {
            return format!(
                "内置抓包{label}：已捕获登录 UID {uid}，等待{}数据。",
                pending.join("、")
            );
        }
        format!(
            "内置抓包{label}：已捕获登录 UID {uid}，等待{}数据；{guide}",
            pending.join("、")
        )
    }

    /// Renders the full diagnostic string attached to terminal sync failures.
    pub(super) fn full(&self, counts: Counts) -> String {
        let stage = self.stage();
        let listening = if self.listening {
            "已启动"
        } else {
            "未启动"
        };
        let uid = self
            .uid
            .map_or_else(|| "未验证".to_owned(), |uid| uid.to_string());
        let saved = present_label(saved_categories(counts));
        let error = self.transport_error.as_deref().unwrap_or("无");
        let mut text = format!(
            "诊断：阶段 {}；监听{listening}；帧 {}，解密命令 {}，握手 {}，UID {uid}；\
             已保存 {saved}；类别计数 角色 {}、武器 {}、圣遗物 {}、成就 {}；\
             最近传输错误：{error}",
            stage.meta().label,
            self.frames,
            self.decrypted,
            self.handshake_events,
            counts.characters,
            counts.weapons,
            counts.artifacts,
            counts.achievements,
        );
        let guide = self.achievement_guide();
        if stage == Stage::Data && !guide.is_empty() {
            text.push('；');
            text.push_str(guide);
        }
        text
    }

    /// Describes the saved categories a terminal stop left incomplete.
    pub(super) fn partial_note(counts: Counts) -> Option<String> {
        let categories = saved_categories(counts);
        let pending = pending(categories);
        if pending.is_empty() {
            return None;
        }
        let present = present(categories);
        Some(if present.is_empty() {
            "部分结果：四类数据均未保存".to_owned()
        } else {
            format!(
                "部分结果：已保存 {}，{}尚未收齐",
                present.join("、"),
                pending.join("、")
            )
        })
    }

    fn received_categories(&self) -> [(&'static str, bool); 4] {
        [
            ("角色", self.received.characters),
            ("武器", self.received.items),
            ("圣遗物", self.received.items),
            ("成就", self.received.achievements),
        ]
    }

    fn achievement_guide(&self) -> &'static str {
        if self.received.achievements {
            ""
        } else {
            ACHIEVEMENT_GUIDE
        }
    }
}

fn saved_categories(counts: Counts) -> [(&'static str, bool); 4] {
    [
        ("角色", counts.characters > 0),
        ("武器", counts.weapons > 0),
        ("圣遗物", counts.artifacts > 0),
        ("成就", counts.achievements > 0),
    ]
}

fn present(categories: [(&'static str, bool); 4]) -> Vec<&'static str> {
    categories
        .into_iter()
        .filter_map(|(label, received)| received.then_some(label))
        .collect()
}

fn pending(categories: [(&'static str, bool); 4]) -> Vec<&'static str> {
    categories
        .into_iter()
        .filter_map(|(label, received)| (!received).then_some(label))
        .collect()
}

fn present_label(categories: [(&'static str, bool); 4]) -> String {
    let present = present(categories);
    if present.is_empty() {
        "无".to_owned()
    } else {
        present.join("、")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn diagnosed(
        frames: u64,
        decrypted: u64,
        handshake_events: u64,
        uid: Option<u32>,
    ) -> Diagnosis {
        Diagnosis::new(
            frames,
            decrypted,
            handshake_events,
            uid,
            Received::default(),
            None,
        )
    }

    #[test]
    fn picks_the_most_specific_stage_from_observed_progress() {
        assert_eq!(Diagnosis::default().stage(), Stage::Listening);
        assert_eq!(diagnosed(0, 0, 0, None).stage(), Stage::Traffic);
        assert_eq!(diagnosed(1, 0, 0, None).stage(), Stage::Decryption);
        assert_eq!(diagnosed(2, 1, 0, None).stage(), Stage::Handshake);
        assert_eq!(diagnosed(3, 1, 1, None).stage(), Stage::Uid);
        assert_eq!(diagnosed(4, 2, 1, Some(800_000_001)).stage(), Stage::Data);
    }

    #[test]
    fn every_stage_has_distinct_waiting_guidance() {
        let cases = [
            Diagnosis::default(),
            diagnosed(0, 0, 0, None),
            diagnosed(1, 0, 0, None),
            diagnosed(2, 1, 0, None),
            diagnosed(3, 1, 1, None),
            diagnosed(4, 2, 1, Some(800_000_001)),
        ];
        let mut messages = std::collections::BTreeSet::new();
        for diagnosis in cases {
            let message = diagnosis.waiting();
            assert!(
                message.contains(diagnosis.stage().meta().label),
                "{message}"
            );
            assert!(messages.insert(message), "重复的阶段文案");
        }
        assert_eq!(messages.len(), 6);
    }

    #[test]
    fn incomplete_data_guides_the_player_to_the_achievement_screen() {
        let mut diagnosis = diagnosed(4, 2, 1, Some(800_000_001));
        diagnosis.received.items = true;
        diagnosis.received.characters = true;

        let waiting = diagnosis.waiting();
        assert!(waiting.contains("等待成就数据"));
        assert!(waiting.contains("打开一次游戏内成就界面"));
        assert!(
            diagnosis
                .full(Counts::default())
                .contains("打开一次游戏内成就界面")
        );

        diagnosis.received.achievements = true;
        assert!(!diagnosis.waiting().contains("打开一次游戏内成就界面"));
    }

    #[test]
    fn full_diagnostic_lists_stage_counts_and_last_transport_error() {
        let mut diagnosis = diagnosed(7, 3, 1, Some(800_000_001));
        diagnosis.received.items = true;
        diagnosis.transport_error = Some("内置抓包辅助进程已退出".to_owned());
        let counts = Counts {
            characters: 3,
            weapons: 5,
            artifacts: 4,
            achievements: 2,
        };

        let text = diagnosis.full(counts);
        assert!(text.contains("阶段 数据未齐"));
        assert!(text.contains("监听已启动"));
        assert!(text.contains("帧 7，解密命令 3，握手 1，UID 800000001"));
        assert!(text.contains("角色 3、武器 5、圣遗物 4、成就 2"));
        assert!(text.contains("最近传输错误：内置抓包辅助进程已退出"));
    }

    #[test]
    fn partial_note_uses_saved_categories_instead_of_the_current_session() {
        let counts = Counts {
            characters: 3,
            weapons: 5,
            artifacts: 0,
            achievements: 0,
        };
        assert_eq!(
            Diagnosis::partial_note(counts).as_deref(),
            Some("部分结果：已保存 角色、武器，圣遗物、成就尚未收齐")
        );

        let complete = Counts {
            characters: 3,
            weapons: 5,
            artifacts: 4,
            achievements: 2,
        };
        assert_eq!(Diagnosis::partial_note(complete), None);
    }

    #[test]
    fn a_listener_that_never_started_reports_the_first_stage_and_error() {
        let message = Diagnosis::not_started("拒绝访问");
        assert!(message.contains("内置抓包监听未启动：拒绝访问"));
        assert!(message.contains("已改为直接启动游戏"));
        assert!(!message.contains("帧 "));
        assert!(!message.contains("最近传输错误"));
    }
}
