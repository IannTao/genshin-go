use super::{Character, artifact_name, identity, labeled};
use crate::{
    encyclopedia::{Category as EncyclopediaCategory, Data, Encyclopedia},
    game_proxy::{EquippedSlot, GameProxyAccess},
    inventory::{ArtifactEntry, artifact_warehouse, equipped_artifacts, stat_label},
    local_db::LocalDb,
    presets::{
        self, Automation, Preset, PresetDraft, PresetSlotBinding, Slot, WearOutcome, WearResult,
        auto_wear::{self, AutoWearSession},
    },
};
use genshin_go_ui::components::{
    ConfirmDialogProps, SwitchSize, action_button, action_button_with, alert_banner_with_id,
    confirm_dialog, empty_state, styled_input, toggle_switch_sized_with,
};
use genshin_go_ui::keyboard::FocusHandle;
use genshin_go_ui::tokens::{BORDER, CARD, MUTED_INK, NAV_ACTIVE_BG, Tone};
use genshin_go_ui::typography::{control_text, muted_text};
use nsh_core::prelude::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Default, PartialEq)]
struct EditorState {
    preset_id: Option<i64>,
    slots: BTreeMap<Slot, PresetSlotBinding>,
    picker: Option<PickerState>,
}

#[derive(Clone, PartialEq)]
struct PickerState {
    slot: Slot,
    set_key: Option<String>,
    descending: bool,
}

#[derive(Clone, PartialEq)]
struct WearState {
    preset_id: i64,
    target_guid: String,
}

/// Equipment refreshed from the agent after one wear execution.
#[derive(Clone, PartialEq)]
pub(in crate::roster) struct RefreshedEquipment {
    pub(in crate::roster) character_guid: String,
    pub(in crate::roster) slots: Vec<EquippedSlot>,
}

/// Stable signals owned by the roster panel so the editor survives detail rerenders.
#[derive(Clone, Copy)]
pub(in crate::roster) struct PresetSignals {
    editor: Signal<Option<EditorState>>,
    name: Signal<String>,
    confirm_delete: Signal<Option<i64>>,
    delete_handle: Signal<Option<FocusHandle>>,
    error: Signal<Option<String>>,
    notice: Signal<Option<String>>,
    revision: Signal<u64>,
    wear: Signal<Option<WearState>>,
    refreshed: Signal<Option<RefreshedEquipment>>,
    auto_config: Signal<Option<i64>>,
    scene_input: Signal<String>,
}

impl PresetSignals {
    pub(in crate::roster) fn new(revision: Signal<u64>) -> Self {
        Self {
            editor: signal(None::<EditorState>),
            name: signal(String::new()),
            confirm_delete: signal(None::<i64>),
            delete_handle: signal(None),
            error: signal(None::<String>),
            notice: signal(None::<String>),
            revision,
            wear: signal(None::<WearState>),
            refreshed: signal(None::<RefreshedEquipment>),
            auto_config: signal(None::<i64>),
            scene_input: signal(String::new()),
        }
    }

    /// Clears transient editor state when the active UID changes.
    pub(in crate::roster) fn reset(&self) {
        if self.editor.get_untracked().is_some() {
            self.editor.set(None);
        }
        if !self.name.get_untracked().is_empty() {
            self.name.set(String::new());
        }
        if self.confirm_delete.get_untracked().is_some() {
            self.confirm_delete.set(None);
        }
        if self.error.get_untracked().is_some() {
            self.error.set(None);
        }
        if self.notice.get_untracked().is_some() {
            self.notice.set(None);
        }
        if self.wear.get_untracked().is_some() {
            self.wear.set(None);
        }
        if self.refreshed.get_untracked().is_some() {
            self.refreshed.set(None);
        }
        if self.auto_config.get_untracked().is_some() {
            self.auto_config.set(None);
        }
        if !self.scene_input.get_untracked().is_empty() {
            self.scene_input.set(String::new());
        }
    }

    /// Returns equipment refreshed after the last wear, if any.
    pub(in crate::roster) fn refreshed(&self) -> Option<RefreshedEquipment> {
        self.refreshed.get()
    }

    fn open_create(&self) {
        self.name.set(String::new());
        self.error.set(None);
        self.confirm_delete.set(None);
        self.editor.set(Some(EditorState::default()));
    }

    fn open_edit(&self, preset: &Preset) {
        self.name.set(preset.name.clone());
        self.error.set(None);
        self.confirm_delete.set(None);
        self.editor.set(Some(EditorState {
            preset_id: Some(preset.id),
            slots: preset
                .slots
                .iter()
                .map(|binding| (binding.slot, binding.clone()))
                .collect(),
            picker: None,
        }));
    }

    fn close(&self) {
        self.editor.set(None);
        self.name.set(String::new());
        self.error.set(None);
        self.confirm_delete.set(None);
        if self.wear.get_untracked().is_some() {
            self.wear.set(None);
        }
    }

    fn update(&self, change: impl FnOnce(&mut EditorState)) {
        let Some(mut state) = self.editor.get_untracked() else {
            return;
        };
        change(&mut state);
        self.editor.set(Some(state));
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "preset section shares the character detail database, roster, proxy, and auto-wear session"
)]
pub(super) fn section(
    db: &LocalDb,
    uid: &str,
    character: &Character,
    roster: &[Character],
    encyclopedia: Option<Encyclopedia>,
    game_proxy: &GameProxyAccess,
    auto_wear: &AutoWearSession,
    signals: &PresetSignals,
) -> View {
    let db = db.clone();
    let uid = uid.to_owned();
    let character = character.clone();
    let roster = roster.to_vec();
    let proxy = game_proxy.clone();
    let auto_wear = auto_wear.clone();
    let signals = *signals;
    view()
        .test_id("profile-character-detail-presets")
        .child(dynamic(move || {
            let data = encyclopedia
                .as_ref()
                .and_then(|encyclopedia| encyclopedia.data().ok());
            render(
                &db,
                &uid,
                &character,
                &roster,
                data.as_deref(),
                &proxy,
                &auto_wear,
                &signals,
            )
        }))
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "rendering the preset list coordinates storage, proxy status, auto-wear session, and editor state"
)]
fn render(
    db: &LocalDb,
    uid: &str,
    character: &Character,
    roster: &[Character],
    data: Option<&Data>,
    proxy: &GameProxyAccess,
    auto_wear: &AutoWearSession,
    signals: &PresetSignals,
) -> View {
    let _ = signals.revision.get();
    let editor = signals.editor.get();
    let confirm_delete = signals.confirm_delete.get();
    let wear = signals.wear.get();
    let auto_config = signals.auto_config.get();
    let error = signals.error.get();
    let notice = signals.notice.get();
    let writable = proxy.status().writable();
    let current_scene_id = proxy.scene_id();
    let gate = wear_gate(proxy, uid);
    let (warehouse, warehouse_error) = match artifact_warehouse(db, uid) {
        Ok(warehouse) => (warehouse, None),
        Err(error) => {
            log::warn!("读取圣遗物仓库失败：{error}");
            (
                Vec::new(),
                Some(crate::error_text::local_db(&error).to_owned()),
            )
        }
    };
    let mut section = view().gap_2().child(
        view()
            .key("profile-preset-header")
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(control_text("圣遗物预设").font_weight(FontWeight::BOLD))
            .child(create_control(writable, editor.is_some(), signals)),
    );
    if let Some(error) = warehouse_error {
        section = section.child(alert_banner_with_id(
            "profile-preset-warehouse-error",
            Tone::Danger,
            format!("无法读取圣遗物仓库：{error}"),
        ));
    }
    if !writable {
        section = section.child(
            view()
                .key("profile-preset-readonly")
                .test_id("profile-character-detail-preset-readonly")
                .child(
                    control_text(
                        "代理离线或版本不匹配：已有预设仅可浏览，新建、编辑与删除已禁用。",
                    )
                    .text_color(MUTED_INK),
                ),
        );
    }
    if let Some(error) = error {
        section = section.child(alert_banner_with_id(
            "profile-preset-error",
            Tone::Danger,
            error,
        ));
    }
    if let Some(notice) = notice {
        section = section.child(alert_banner_with_id(
            "profile-preset-notice",
            Tone::Warning,
            notice,
        ));
    }
    match presets::list_character_presets(db, uid, &identity(character)) {
        Ok(stored) => {
            if stored.is_empty() && editor.is_none() {
                section = section.child(
                    empty_state(
                        "暂无圣遗物预设",
                        "预设会按五件圣遗物保存部位绑定；空位在穿戴时保留该部位当前装备。",
                        None,
                    )
                    .test_id("profile-character-detail-preset-empty"),
                );
            }
            section = section.children(stored.iter().enumerate().map(|(index, preset)| {
                preset_card(
                    index,
                    db,
                    uid,
                    preset,
                    character,
                    roster,
                    data,
                    proxy,
                    auto_wear,
                    CardFlags {
                        writable,
                        configuring_auto: auto_config == Some(preset.id),
                    },
                    current_scene_id,
                    &gate,
                    wear.as_ref().filter(|wear| wear.preset_id == preset.id),
                    &warehouse,
                    signals,
                )
                .key(format!("profile-preset-card-{}", preset.id))
            }));
            if let Some(id) = confirm_delete
                && let Some(preset) = stored.iter().find(|preset| preset.id == id)
            {
                section = section.child(
                    delete_preset_dialog(db, uid, character, preset, data, signals)
                        .key("profile-preset-delete-dialog"),
                );
            }
        }
        Err(error) => {
            section = section.child(alert_banner_with_id(
                "profile-preset-list-error",
                Tone::Danger,
                format!(
                    "无法读取圣遗物预设：{}",
                    crate::error_text::local_db(&error)
                ),
            ));
        }
    }
    if let Some(state) = editor {
        section = section.child(
            editor_view(db, uid, character, data, signals, &state, &warehouse)
                .key("profile-preset-editor"),
        );
    }
    section
}

struct WearGate {
    enabled: bool,
    reason: String,
}

fn wear_gate(proxy: &GameProxyAccess, uid: &str) -> WearGate {
    let status = proxy.status();
    if !status.writable() {
        return WearGate {
            enabled: false,
            reason: status
                .read_only_hint()
                .unwrap_or("游戏内代理不可用，已禁用穿戴。")
                .to_owned(),
        };
    }
    match proxy.active_uid() {
        None => WearGate {
            enabled: false,
            reason: "代理未上报已验证的实际登录 UID，已禁用穿戴。".into(),
        },
        Some(active) if active != uid => WearGate {
            enabled: false,
            reason: format!("实际登录 UID {active} 与当前浏览 UID {uid} 不一致，已禁用穿戴。"),
        },
        Some(_) => WearGate {
            enabled: true,
            reason: String::new(),
        },
    }
}

fn create_control(writable: bool, editing: bool, signals: &PresetSignals) -> View {
    if !writable {
        return view()
            .test_id("profile-character-detail-preset-create-disabled")
            .child(control_text("新建圣遗物预设（代理未连接，只读）").text_color(MUTED_INK));
    }
    if editing {
        return view();
    }
    let signals = *signals;
    action_button("新建圣遗物预设", move || signals.open_create())
        .test_id("profile-character-detail-preset-create")
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
}

#[derive(Clone, Copy)]
struct CardFlags {
    writable: bool,
    configuring_auto: bool,
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "one preset card owns its bindings, wear targets, actions, and delete confirmation"
)]
fn preset_card(
    index: usize,
    db: &LocalDb,
    uid: &str,
    preset: &Preset,
    character: &Character,
    roster: &[Character],
    data: Option<&Data>,
    proxy: &GameProxyAccess,
    auto_wear: &AutoWearSession,
    flags: CardFlags,
    current_scene_id: Option<u32>,
    gate: &WearGate,
    wear: Option<&WearState>,
    warehouse: &[ArtifactEntry],
    signals: &PresetSignals,
) -> View {
    let CardFlags {
        writable,
        configuring_auto,
    } = flags;
    let mut card = view()
        .test_id(&format!("profile-character-detail-preset-{index}"))
        .gap_1()
        .p(px(12.0))
        .rounded(px(6.0))
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
        .child(
            view()
                .test_id(&format!("profile-character-detail-preset-{index}-name"))
                .child(control_text(preset.name.clone()).font_weight(FontWeight::BOLD)),
        )
        .child(labeled(
            &format!("profile-character-detail-preset-{index}-slots"),
            slot_summary(preset, data, warehouse),
        ))
        .child(automation_section(
            index,
            db,
            uid,
            preset,
            character,
            roster,
            data,
            auto_wear,
            writable,
            current_scene_id,
            configuring_auto,
            signals,
        ));
    if let Some(result) = &preset.result {
        card = card
            .child(labeled(
                &format!("profile-character-detail-preset-{index}-result"),
                format!("上次穿戴：{}", result.outcome.label()),
            ))
            .children(Slot::ALL.into_iter().map(|slot| {
                let detail = result
                    .slots
                    .iter()
                    .find(|result| result.slot == slot)
                    .map_or_else(
                        || "无结果".to_owned(),
                        |result| {
                            if result.detail.trim().is_empty() {
                                result.status.label().to_owned()
                            } else {
                                result.detail.clone()
                            }
                        },
                    );
                labeled(
                    &format!(
                        "profile-character-detail-preset-{index}-result-slot-{}",
                        slot.key()
                    ),
                    format!("{}：{detail}", slot.label()),
                )
            }));
        if !result.affected_characters.is_empty() {
            card = card.child(labeled(
                &format!("profile-character-detail-preset-{index}-result-affected"),
                format!("受影响角色：{}", result.affected_characters.join("、")),
            ));
        }
        if !result.conflicts.is_empty() {
            card = card.child(labeled(
                &format!("profile-character-detail-preset-{index}-result-conflicts"),
                format!(
                    "冲突：{}",
                    result
                        .conflicts
                        .iter()
                        .map(presets::PresetConflict::description)
                        .collect::<Vec<_>>()
                        .join("；")
                ),
            ));
        } else if result.outcome == WearOutcome::Conflict {
            card = card.child(labeled(
                &format!("profile-character-detail-preset-{index}-result-conflicts"),
                "冲突：同组其他预设冲突，整组放弃，未写入游戏",
            ));
        }
    }
    if gate.enabled {
        let wear_signals = *signals;
        let preset_id = preset.id;
        let default_target = identity(character);
        card = card.child(
            action_button("穿戴", move || {
                wear_signals.error.set(None);
                wear_signals.wear.set(Some(WearState {
                    preset_id,
                    target_guid: default_target.clone(),
                }));
            })
            .test_id(&format!("profile-character-detail-preset-{index}-wear"))
            .bg(CARD)
            .border_1()
            .border_color(BORDER),
        );
        if let Some(wear) = wear {
            card = card.child(wear_picker(
                index, preset, roster, data, db, uid, proxy, signals, wear,
            ));
        }
    } else if !gate.reason.is_empty() {
        card = card.child(
            view()
                .test_id(&format!(
                    "profile-character-detail-preset-{index}-wear-disabled"
                ))
                .child(control_text(format!("穿戴不可用：{}", gate.reason)).text_color(MUTED_INK)),
        );
    }
    if writable {
        let signals = *signals;
        let edit_preset = preset.clone();
        let edit_signals = signals;
        let delete_signals = signals;
        let delete_id = preset.id;
        card = card.child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    action_button("编辑预设", move || edit_signals.open_edit(&edit_preset))
                        .test_id(&format!("profile-character-detail-preset-{index}-edit"))
                        .bg(CARD)
                        .border_1()
                        .border_color(BORDER),
                )
                .child({
                    let (button, handle) = action_button_with(
                        "删除预设",
                        move || {
                            delete_signals.confirm_delete.set(Some(delete_id));
                        },
                        None,
                    );
                    signals.delete_handle.set(handle);
                    button
                        .test_id(&format!("profile-character-detail-preset-{index}-delete"))
                        .bg(CARD)
                        .border_1()
                        .border_color(BORDER)
                }),
        );
    }
    card
}

fn delete_preset_dialog(
    db: &LocalDb,
    uid: &str,
    character: &Character,
    preset: &Preset,
    data: Option<&Data>,
    signals: &PresetSignals,
) -> nsh_core::element::Dialog {
    let signals = *signals;
    let cancel_signals = signals;
    let accept_signals = signals;
    let preset_id = preset.id;
    let db = db.clone();
    let uid = uid.to_owned();
    let character_name = display_name(character, data);
    let preset_name = preset.name.clone();
    confirm_dialog(
        ConfirmDialogProps {
            dialog_test_id: "profile-preset-delete-dialog",
            card_test_id: "profile-preset-delete-card",
            body_test_id: "profile-preset-delete-body",
            cancel_test_id: "profile-preset-delete-cancel",
            accept_test_id: "profile-preset-delete-confirm",
            title: format!("删除预设「{preset_name}」？").into(),
            body: format!(
                "UID {uid} · 角色 {character_name} · 预设「{preset_name}」。删除后无法恢复，该角色的其他预设与圣遗物仓库记录会保留。"
            )
            .into(),
            cancel_label: "取消".into(),
            accept_label: "确认删除".into(),
            destructive: true,
            restore_to: signals.delete_handle.get_untracked(),
        },
        move || cancel_signals.confirm_delete.set(None),
        move || {
            accept_signals.confirm_delete.set(None);
            match presets::delete_preset(&db, &uid, preset_id) {
                Ok(()) => {
                    if accept_signals
                        .editor
                        .get_untracked()
                        .and_then(|state| state.preset_id)
                        == Some(preset_id)
                    {
                        accept_signals.editor.set(None);
                        accept_signals.name.set(String::new());
                    }
                    if accept_signals.auto_config.get_untracked() == Some(preset_id) {
                        accept_signals.auto_config.set(None);
                    }
                    accept_signals.error.set(None);
                    accept_signals.revision.update(|value| *value += 1);
                }
                Err(error) => {
                    accept_signals
                        .error
                        .set(Some(format!("无法删除圣遗物预设：{}", crate::error_text::local_db(&error))));
                }
            }
        },
    )
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "one target picker needs the roster, preset, proxy, and shared signals"
)]
fn wear_picker(
    index: usize,
    preset: &Preset,
    roster: &[Character],
    data: Option<&Data>,
    db: &LocalDb,
    uid: &str,
    proxy: &GameProxyAccess,
    signals: &PresetSignals,
    wear: &WearState,
) -> View {
    let mut picker = view()
        .key("profile-preset-wear")
        .test_id(&format!(
            "profile-character-detail-preset-{index}-wear-picker"
        ))
        .gap_2()
        .p(px(12.0))
        .rounded(px(6.0))
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
        .child(
            view()
                .test_id(&format!(
                    "profile-character-detail-preset-{index}-wear-picker-title"
                ))
                .child(control_text("选择穿戴目标角色").font_weight(FontWeight::BOLD)),
        );
    let preset_id = preset.id;
    for (target_index, target) in roster.iter().enumerate() {
        let target_guid = identity(target);
        let selected = target_guid == wear.target_guid;
        let target_signals = *signals;
        let choice = target_guid.clone();
        let name = display_name(target, data);
        let label = if target_guid == preset.character_guid {
            format!("{name}（当前角色）")
        } else {
            name
        };
        picker = picker.child(
            action_button(label, move || {
                target_signals.wear.set(Some(WearState {
                    preset_id,
                    target_guid: choice.clone(),
                }));
            })
            .test_id(&format!(
                "profile-character-detail-preset-{index}-wear-target-{target_index}"
            ))
            .bg(move || if selected { NAV_ACTIVE_BG } else { CARD }),
        );
    }
    let valid = roster
        .iter()
        .find(|target| identity(target) == wear.target_guid)
        .is_some_and(|target| wear_guid(target).is_some());
    if !valid {
        picker = picker.child(
            view()
                .test_id(&format!(
                    "profile-character-detail-preset-{index}-wear-target-invalid"
                ))
                .child(
                    control_text("目标角色不属于当前 UID 或缺少游戏内实例编号，无法穿戴。")
                        .text_color(MUTED_INK),
                ),
        );
    }
    let confirm_signals = *signals;
    let cancel_signals = *signals;
    let target_guid = wear.target_guid.clone();
    let db = db.clone();
    let uid = uid.to_owned();
    let roster = roster.to_vec();
    let names = roster
        .iter()
        .filter_map(|character| {
            wear_guid(character).map(|guid| (guid, display_name(character, data)))
        })
        .collect::<Vec<_>>();
    let proxy = proxy.clone();
    let mut actions = view().flex_row().flex_wrap().gap_2();
    if valid {
        actions = actions.child(
            action_button("确认穿戴", move || {
                let result = execute_wear(
                    &db,
                    &uid,
                    preset_id,
                    &roster,
                    &names,
                    &proxy,
                    &target_guid,
                    confirm_signals,
                );
                match result {
                    Ok(()) => {
                        confirm_signals.error.set(None);
                        confirm_signals.wear.set(None);
                        confirm_signals.revision.update(|value| *value += 1);
                    }
                    Err(error) => {
                        confirm_signals.error.set(Some(format!(
                            "无法穿戴圣遗物预设：{}",
                            crate::error_text::local_db(&error)
                        )));
                    }
                }
            })
            .test_id(&format!(
                "profile-character-detail-preset-{index}-wear-confirm"
            ))
            .bg(CARD)
            .border_1()
            .border_color(BORDER),
        );
    }
    actions = actions.child(
        action_button("取消穿戴", move || {
            cancel_signals.wear.set(None);
        })
        .test_id(&format!(
            "profile-character-detail-preset-{index}-wear-cancel"
        ))
        .bg(CARD)
        .border_1()
        .border_color(BORDER),
    );
    picker.child(actions)
}

#[expect(
    clippy::too_many_lines,
    reason = "the editor view wires the preset header, slot rows, picker, and save actions together"
)]
fn editor_view(
    db: &LocalDb,
    uid: &str,
    character: &Character,
    data: Option<&Data>,
    signals: &PresetSignals,
    state: &EditorState,
    warehouse: &[ArtifactEntry],
) -> View {
    let title = if state.preset_id.is_some() {
        "编辑圣遗物预设"
    } else {
        "新建圣遗物预设"
    };
    let name_signals = *signals;
    let mut editor = view()
        .test_id("profile-preset-editor")
        .gap_2()
        .p(px(12.0))
        .rounded(px(6.0))
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
        .child(control_text(title).font_weight(FontWeight::BOLD))
        .child(
            view().gap_1().child(control_text("预设名称")).child(
                styled_input()
                    .test_id("profile-preset-editor-name")
                    .label("预设名称")
                    .placeholder("例如：深渊输出")
                    .value(move || name_signals.name.get())
                    .on_change(move |value: &str| {
                        name_signals.name.set(value.to_owned());
                    }),
            ),
        );
    for slot in Slot::ALL {
        editor = editor.child(slot_row(
            slot,
            db,
            uid,
            &character.key,
            data,
            signals,
            state,
            warehouse,
        ));
    }
    let save_signals = *signals;
    let cancel_signals = *signals;
    let character_guid = identity(character);
    let config_id = character
        .config_id
        .clone()
        .unwrap_or_else(|| character.key.clone());
    let character_name = character.key.clone();
    let preset_id = state.preset_id;
    let slots: Vec<PresetSlotBinding> = state.slots.values().cloned().collect();
    let db = db.clone();
    let uid = uid.to_owned();
    editor = editor.child(
        view()
            .flex_row()
            .flex_wrap()
            .gap_2()
            .child(
                action_button("保存预设", move || {
                    let name = save_signals.name.get_untracked();
                    let result = if let Some(preset_id) = preset_id {
                        presets::update_preset(&db, &uid, preset_id, &name, &slots)
                    } else {
                        presets::save_preset(
                            &db,
                            &PresetDraft {
                                uid: uid.clone(),
                                character_guid: character_guid.clone(),
                                config_id: config_id.clone(),
                                character_name: character_name.clone(),
                                name,
                                slots: slots.clone(),
                            },
                        )
                        .map(|_| ())
                    };
                    match result {
                        Ok(()) => {
                            save_signals.editor.set(None);
                            save_signals.name.set(String::new());
                            save_signals.error.set(None);
                            save_signals.revision.update(|value| *value += 1);
                        }
                        Err(error) => save_signals.error.set(Some(error)),
                    }
                })
                .test_id("profile-preset-editor-save")
                .bg(CARD)
                .border_1()
                .border_color(BORDER),
            )
            .child(
                action_button("取消编辑", move || cancel_signals.close())
                    .test_id("profile-preset-editor-cancel")
                    .bg(CARD)
                    .border_1()
                    .border_color(BORDER),
            ),
    );
    if let Some(picker) = &state.picker {
        editor = editor.child(picker_view(data, signals, state, picker, warehouse));
    }
    editor
}

#[expect(
    clippy::too_many_arguments,
    reason = "one slot row needs its database context, character, theme data, and shared editor state"
)]
#[expect(
    clippy::too_many_lines,
    reason = "one slot row keeps the picker, warehouse actions, and equipped preview in one place"
)]
fn slot_row(
    slot: Slot,
    db: &LocalDb,
    uid: &str,
    character_key: &str,
    data: Option<&Data>,
    signals: &PresetSignals,
    state: &EditorState,
    warehouse: &[ArtifactEntry],
) -> View {
    let test_id = format!("profile-preset-editor-slot-{}", slot.key());
    let binding = state.slots.get(&slot);
    let summary = binding.map_or_else(
        || format!("{}：空位（穿戴时保留当前装备）", slot.label()),
        |binding| {
            format!(
                "{}：{}",
                slot.label(),
                binding_text(data, binding, warehouse)
            )
        },
    );
    let selected = binding.map_or_else(
        || "尚未选择圣遗物".to_owned(),
        |binding| format!("已选：{}", binding_text(data, binding, warehouse)),
    );
    let warehouse_signals = *signals;
    let current_signals = *signals;
    let clear_signals = *signals;
    let db = db.clone();
    let uid = uid.to_owned();
    let character_key = character_key.to_owned();
    view()
        .test_id(&test_id)
        .gap_1()
        .child(labeled(&format!("{test_id}-summary"), summary))
        .child(labeled(&format!("{test_id}-selected"), selected))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    action_button("从圣遗物仓库选择", move || {
                        warehouse_signals.error.set(None);
                        warehouse_signals.update(|state| {
                            state.picker = Some(PickerState {
                                slot,
                                set_key: None,
                                descending: true,
                            });
                        });
                    })
                    .test_id(&format!("profile-preset-editor-warehouse-{}", slot.key()))
                    .bg(CARD)
                    .border_1()
                    .border_color(BORDER),
                )
                .child(
                    action_button("把当前装备填入", move || {
                        current_signals.error.set(None);
                        match equipped_artifacts(&db, &uid, &character_key) {
                            Ok(Some(snapshot)) => {
                                match snapshot
                                    .artifacts
                                    .iter()
                                    .find(|artifact| artifact.slot_key == slot.key())
                                {
                                    Some(artifact) => {
                                        current_signals.update(|state| {
                                            state.slots.insert(
                                                slot,
                                                PresetSlotBinding {
                                                    slot,
                                                    instance_guid: artifact.instance_guid.clone(),
                                                    fingerprint: artifact.instance_guid.clone(),
                                                    set_key: artifact.set_key.clone(),
                                                    rarity: artifact.rarity,
                                                    level: artifact.level,
                                                    main_stat_key: artifact.main_stat_key.clone(),
                                                },
                                            );
                                            state.picker = None;
                                        });
                                    }
                                    None => current_signals.error.set(Some(format!(
                                        "当前装备没有{}，请从圣遗物仓库选择",
                                        slot.label()
                                    ))),
                                }
                            }
                            Ok(None) => current_signals
                                .error
                                .set(Some("暂无可填入的当前装备快照".into())),
                            Err(error) => current_signals.error.set(Some(format!(
                                "无法读取当前装备：{}",
                                crate::error_text::local_db(&error)
                            ))),
                        }
                    })
                    .test_id(&format!("profile-preset-editor-current-{}", slot.key()))
                    .bg(CARD)
                    .border_1()
                    .border_color(BORDER),
                )
                .child(
                    action_button("清空为空位", move || {
                        clear_signals.update(|state| {
                            state.slots.remove(&slot);
                        });
                    })
                    .test_id(&format!("profile-preset-editor-clear-{}", slot.key()))
                    .bg(CARD)
                    .border_1()
                    .border_color(BORDER),
                ),
        )
}

#[expect(
    clippy::too_many_lines,
    reason = "one picker keeps its filters, ordering control, and artifact rows together"
)]
fn picker_view(
    data: Option<&Data>,
    signals: &PresetSignals,
    state: &EditorState,
    picker: &PickerState,
    warehouse: &[ArtifactEntry],
) -> View {
    let slot = picker.slot;
    let set_keys: BTreeSet<&str> = warehouse
        .iter()
        .filter(|artifact| artifact.slot_key == slot.key())
        .map(|artifact| artifact.set_key.as_str())
        .collect();
    let mut artifacts: Vec<&ArtifactEntry> = warehouse
        .iter()
        .filter(|artifact| artifact.slot_key == slot.key())
        .filter(|artifact| {
            picker
                .set_key
                .as_deref()
                .is_none_or(|set_key| artifact.set_key == set_key)
        })
        .collect();
    artifacts.sort_by(|first, second| {
        let by_level = if picker.descending {
            second.level.cmp(&first.level)
        } else {
            first.level.cmp(&second.level)
        };
        by_level
            .then_with(|| second.rarity.cmp(&first.rarity))
            .then_with(|| first.set_key.cmp(&second.set_key))
            .then_with(|| first.instance_guid.cmp(&second.instance_guid))
    });
    let current_guid = state
        .slots
        .get(&slot)
        .map(|binding| binding.instance_guid.as_str());
    let mut filters = view().flex_row().flex_wrap().gap_2().child(filter_button(
        signals,
        None,
        picker.set_key.is_none(),
        "全部套装".to_owned(),
        "profile-preset-picker-filter-all",
    ));
    for (index, set_key) in set_keys.iter().enumerate() {
        filters = filters.child(filter_button(
            signals,
            Some(*set_key),
            picker.set_key.as_deref() == Some(*set_key),
            artifact_name(data, set_key),
            &format!("profile-preset-picker-filter-{index}"),
        ));
    }
    let sort_signals = *signals;
    let picker_signals = *signals;
    let mut list = view()
        .test_id("profile-preset-picker-list")
        .gap_1()
        .child(control_text(if artifacts.is_empty() {
            "该部位暂无可用圣遗物".to_owned()
        } else {
            format!("共 {} 件可用圣遗物", artifacts.len())
        }));
    for (index, artifact) in artifacts.iter().enumerate() {
        let select_signals = *signals;
        let instance = (*artifact).clone();
        list = list.child(
            view()
                .test_id(&format!("profile-preset-picker-artifact-{index}"))
                .gap_1()
                .p(px(8.0))
                .rounded(px(6.0))
                .bg(CARD)
                .border_1()
                .border_color(BORDER)
                .child(labeled(
                    &format!("profile-preset-picker-artifact-{index}-summary"),
                    format!(
                        "{} · +{} · 主词条：{} · 副词条：{}",
                        artifact_name(data, &artifact.set_key),
                        artifact.level,
                        stat_label(&artifact.main_stat_key),
                        substat_summary(&instance)
                    ),
                ))
                .child(
                    action_button(
                        if current_guid == Some(artifact.instance_guid.as_str()) {
                            "已选择"
                        } else {
                            "选择"
                        },
                        move || {
                            select_signals.update(|state| {
                                state.slots.insert(
                                    slot,
                                    PresetSlotBinding {
                                        slot,
                                        instance_guid: instance.instance_guid.clone(),
                                        fingerprint: instance.instance_guid.clone(),
                                        set_key: instance.set_key.clone(),
                                        rarity: instance.rarity,
                                        level: instance.level,
                                        main_stat_key: instance.main_stat_key.clone(),
                                    },
                                );
                                state.picker = None;
                            });
                        },
                    )
                    .test_id(&format!("profile-preset-picker-artifact-{index}-select"))
                    .bg(CARD)
                    .border_1()
                    .border_color(BORDER),
                ),
        );
    }
    view()
        .key("profile-preset-picker")
        .test_id("profile-preset-picker")
        .gap_2()
        .p(px(12.0))
        .rounded(px(6.0))
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
        .child(view().test_id("profile-preset-picker-title").child(
            control_text(format!("从仓库选择：{}", slot.label())).font_weight(FontWeight::BOLD),
        ))
        .child(filters)
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    action_button(
                        if picker.descending {
                            "等级：从高到低"
                        } else {
                            "等级：从低到高"
                        },
                        move || {
                            sort_signals.update(|state| {
                                if let Some(picker) = &mut state.picker {
                                    picker.descending = !picker.descending;
                                }
                            });
                        },
                    )
                    .test_id("profile-preset-picker-sort")
                    .bg(CARD)
                    .border_1()
                    .border_color(BORDER),
                )
                .child(
                    action_button("关闭仓库选择", move || {
                        picker_signals.update(|state| state.picker = None);
                    })
                    .test_id("profile-preset-picker-close")
                    .bg(CARD)
                    .border_1()
                    .border_color(BORDER),
                ),
        )
        .child(list)
}

fn filter_button(
    signals: &PresetSignals,
    set_key: Option<&str>,
    active: bool,
    label: String,
    test_id: &str,
) -> View {
    let signals = *signals;
    let set_key = set_key.map(str::to_owned);
    action_button(label, move || {
        signals.update(|state| {
            if let Some(picker) = &mut state.picker {
                picker.set_key.clone_from(&set_key);
            }
        });
    })
    .test_id(test_id)
    .bg(move || if active { NAV_ACTIVE_BG } else { CARD })
}

#[expect(
    clippy::too_many_arguments,
    reason = "wear needs the preset, roster, proxy, and shared signals to resolve and persist"
)]
fn execute_wear(
    db: &LocalDb,
    uid: &str,
    preset_id: i64,
    roster: &[Character],
    names: &[(u64, String)],
    proxy: &GameProxyAccess,
    target_guid: &str,
    signals: PresetSignals,
) -> Result<(), String> {
    let preset =
        presets::read_preset(db, uid, preset_id)?.ok_or_else(|| "圣遗物预设不存在".to_owned())?;
    let target = roster
        .iter()
        .find(|character| identity(character) == target_guid)
        .ok_or_else(|| "目标角色不属于当前 UID".to_owned())?;
    let target_numeric =
        wear_guid(target).ok_or_else(|| "目标角色缺少游戏内实例编号".to_owned())?;
    let status = proxy.status();
    if !status.writable() {
        return Err(status
            .read_only_hint()
            .unwrap_or("游戏内代理不可用")
            .to_owned());
    }
    let active_uid = proxy
        .active_uid()
        .ok_or_else(|| "代理未上报已验证的实际登录 UID".to_owned())?;
    if active_uid != uid {
        return Err(format!(
            "实际登录 UID {active_uid} 与当前浏览 UID {uid} 不一致"
        ));
    }
    let artifacts = proxy.artifacts().map_err(|error| {
        log::warn!("读取代理圣遗物仓库失败：{error}");
        "无法读取代理圣遗物仓库，请稍后重试。".to_owned()
    })?;
    let resolution = presets::resolve_wear(target_numeric, &preset.slots, &artifacts);
    let report = match resolution.command() {
        Some(command) => proxy.wear(command),
        None => Ok(crate::game_proxy::WearReport { slots: Vec::new() }),
    };
    let (outcome, slots) = presets::finish_wear(&resolution, &report);
    let affected_characters = resolution
        .affected_guids
        .iter()
        .map(|guid| {
            names
                .iter()
                .find(|(candidate, _)| candidate == guid)
                .map_or_else(|| "未识别的角色".to_owned(), |(_, name)| name.clone())
        })
        .collect();
    presets::save_result(
        db,
        uid,
        preset_id,
        &WearResult {
            outcome,
            slots,
            affected_characters,
            conflicts: Vec::new(),
            recorded_at: chrono::Utc::now().timestamp(),
        },
    )?;
    match proxy.equipment(target_numeric) {
        Ok(refreshed) => {
            signals.refreshed.set(Some(RefreshedEquipment {
                character_guid: target_guid.to_owned(),
                slots: refreshed,
            }));
            signals.notice.set(None);
        }
        Err(error) => {
            log::warn!("穿戴成功后刷新代理圣遗物失败：{error}");
            signals.notice.set(Some(
                "穿戴已完成，但未能刷新代理圣遗物数据；可稍后重新检查。".into(),
            ));
        }
    }
    Ok(())
}

fn wear_guid(character: &Character) -> Option<u64> {
    character
        .guid
        .as_deref()
        .map(str::trim)
        .filter(|guid| !guid.is_empty())
        .and_then(|guid| guid.parse().ok())
}

fn display_name(character: &Character, data: Option<&Data>) -> String {
    data.and_then(|data| data.by_good_key(&character.key))
        .filter(|entry| entry.category() == EncyclopediaCategory::Characters)
        .zip(data)
        .map_or_else(
            || "未识别的角色".to_owned(),
            |(entry, data)| data.name(entry).to_owned(),
        )
}

fn slot_summary(preset: &Preset, data: Option<&Data>, warehouse: &[ArtifactEntry]) -> String {
    Slot::ALL
        .into_iter()
        .map(|slot| match preset.slot(slot) {
            Some(binding) => format!(
                "{}：{}",
                slot.label(),
                binding_text(data, binding, warehouse)
            ),
            None => format!("{}：空位（穿戴时保留当前装备）", slot.label()),
        })
        .collect::<Vec<_>>()
        .join(" ｜ ")
}

fn binding_text(
    data: Option<&Data>,
    binding: &PresetSlotBinding,
    warehouse: &[ArtifactEntry],
) -> String {
    let mut text = format!(
        "{} +{} {}",
        artifact_name(data, &binding.set_key),
        binding.level,
        stat_label(&binding.main_stat_key)
    );
    if is_missing(binding, warehouse) {
        text.push_str("（缺失）");
    }
    text
}

fn is_missing(binding: &PresetSlotBinding, warehouse: &[ArtifactEntry]) -> bool {
    !warehouse.is_empty()
        && !warehouse
            .iter()
            .any(|artifact| artifact.instance_guid == binding.instance_guid)
}

fn substat_summary(artifact: &ArtifactEntry) -> String {
    if artifact.substats.is_empty() {
        return "无".to_owned();
    }
    artifact
        .substats
        .iter()
        .map(|stat| format!("{} +{}", stat_label(&stat.key), stat.value))
        .collect::<Vec<_>>()
        .join("、")
}

fn automation_status_text(
    enabled: bool,
    writable: bool,
    global_auto_enabled: bool,
) -> &'static str {
    match (enabled, writable, global_auto_enabled) {
        (true, true, true) => "自动换装：已开启",
        (true, true, false) => "自动换装：已开启（等待首页开启全局总开关）",
        (true, false, _) => "自动换装：已开启（代理离线，仅可关闭）",
        (false, true, _) => "自动换装：未开启",
        (false, false, _) => "自动换装：未开启（代理离线不可开启）",
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "one automation block coordinates switch gating, summaries, and the scene/team panel"
)]
fn automation_section(
    index: usize,
    db: &LocalDb,
    uid: &str,
    preset: &Preset,
    character: &Character,
    roster: &[Character],
    data: Option<&Data>,
    auto_wear: &AutoWearSession,
    writable: bool,
    current_scene_id: Option<u32>,
    configuring_auto: bool,
    signals: &PresetSignals,
) -> View {
    let enabled = preset.automation.enabled;
    let status_text = automation_status_text(enabled, writable, auto_wear.is_enabled());
    let toggle_db = db.clone();
    let toggle_uid = uid.to_owned();
    let toggle_preset_id = preset.id;
    let toggle_automation = preset.automation.clone();
    let toggle_auto_wear = auto_wear.clone();
    let toggle_signals = *signals;
    let (auto_switch, _) = toggle_switch_sized_with(
        &format!("profile-character-detail-preset-{index}-auto-toggle"),
        format!("切换预设「{}」自动换装", preset.name),
        move || enabled,
        move || {
            if !enabled && !writable {
                toggle_signals.error.set(Some(
                    "游戏内代理离线或版本不匹配，无法开启预设自动换装。".into(),
                ));
                return;
            }
            let mut next = toggle_automation.clone();
            next.enabled = !enabled;
            save_preset_automation(
                &toggle_db,
                &toggle_uid,
                toggle_preset_id,
                &next,
                &toggle_auto_wear,
                toggle_signals,
            );
        },
        SwitchSize::Compact,
        move || enabled || writable,
    );
    let mut section = view()
        .gap_1()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(labeled(
                    &format!("profile-character-detail-preset-{index}-automation"),
                    status_text,
                ))
                .child(auto_switch),
        )
        .child(labeled(
            &format!("profile-character-detail-preset-{index}-auto-scenes"),
            scene_summary(&preset.automation),
        ))
        .child(labeled(
            &format!("profile-character-detail-preset-{index}-auto-team"),
            team_summary(preset, character, roster, data),
        ));
    if writable {
        let config_signals = *signals;
        let preset_id = preset.id;
        section = section.child(
            action_button(
                if configuring_auto {
                    "收起自动条件"
                } else {
                    "配置自动条件"
                },
                move || {
                    config_signals.error.set(None);
                    if configuring_auto {
                        config_signals.auto_config.set(None);
                    } else {
                        config_signals.scene_input.set(String::new());
                        config_signals.auto_config.set(Some(preset_id));
                    }
                },
            )
            .test_id(&format!(
                "profile-character-detail-preset-{index}-auto-config"
            ))
            .bg(CARD)
            .border_1()
            .border_color(BORDER),
        );
        if configuring_auto {
            section = section.child(automation_config_panel(
                index,
                db,
                uid,
                preset,
                character,
                roster,
                data,
                auto_wear,
                current_scene_id,
                signals,
            ));
        }
    }
    section
}

#[expect(
    clippy::too_many_arguments,
    reason = "the condition editor coordinates scene IDs and teammate picks for one preset"
)]
fn automation_config_panel(
    index: usize,
    db: &LocalDb,
    uid: &str,
    preset: &Preset,
    character: &Character,
    roster: &[Character],
    data: Option<&Data>,
    auto_wear: &AutoWearSession,
    current_scene_id: Option<u32>,
    signals: &PresetSignals,
) -> View {
    view()
        .key(format!("profile-preset-auto-panel-{}", preset.id))
        .test_id(&format!(
            "profile-character-detail-preset-{index}-auto-panel"
        ))
        .gap_2()
        .p(px(12.0))
        .rounded(px(6.0))
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
        .child(scene_condition_editor(
            index,
            db,
            uid,
            preset,
            auto_wear,
            current_scene_id,
            signals,
        ))
        .child(team_condition_editor(
            index, db, uid, preset, character, roster, data, auto_wear, signals,
        ))
}

#[expect(
    clippy::too_many_lines,
    reason = "the scene editor keeps current-scene button, manual input, and removable chips together"
)]
fn scene_condition_editor(
    index: usize,
    db: &LocalDb,
    uid: &str,
    preset: &Preset,
    auto_wear: &AutoWearSession,
    current_scene_id: Option<u32>,
    signals: &PresetSignals,
) -> View {
    let mut block = view()
        .gap_1()
        .child(control_text("场景编号条件（留空表示不限制）").font_weight(FontWeight::BOLD));

    if let Some(scene_id) = current_scene_id {
        let add_db = db.clone();
        let add_uid = uid.to_owned();
        let preset_id = preset.id;
        let automation = preset.automation.clone();
        let add_auto_wear = auto_wear.clone();
        let add_signals = *signals;
        block = block.child(
            action_button(format!("加入当前场景（{scene_id}）"), move || {
                match auto_wear::add_scene_id(&automation.scene_ids, &scene_id.to_string()) {
                    Ok(scene_ids) => {
                        let mut next = automation.clone();
                        next.scene_ids = scene_ids;
                        save_preset_automation(
                            &add_db,
                            &add_uid,
                            preset_id,
                            &next,
                            &add_auto_wear,
                            add_signals,
                        );
                    }
                    Err(error) => add_signals.error.set(Some(error)),
                }
            })
            .test_id(&format!(
                "profile-character-detail-preset-{index}-scene-add-current"
            ))
            .bg(CARD)
            .border_1()
            .border_color(BORDER),
        );
    } else {
        block = block.child(
            view()
                .test_id(&format!(
                    "profile-character-detail-preset-{index}-scene-current-empty"
                ))
                .child(control_text("当前代理尚未上报场景编号").text_color(MUTED_INK)),
        );
    }

    let input_signals = *signals;
    let manual_db = db.clone();
    let manual_uid = uid.to_owned();
    let preset_id = preset.id;
    let manual_automation = preset.automation.clone();
    let manual_auto_wear = auto_wear.clone();
    let manual_signals = *signals;
    block = block.child(
        view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(
                styled_input()
                    .test_id(&format!(
                        "profile-character-detail-preset-{index}-scene-input"
                    ))
                    .label("手动输入场景编号")
                    .placeholder("输入场景编号，如 1001")
                    .value(move || input_signals.scene_input.get())
                    .on_change(move |value: &str| {
                        input_signals.scene_input.set(value.to_owned());
                    }),
            )
            .child(
                action_button("添加场景", move || {
                    let raw = manual_signals.scene_input.get_untracked();
                    match auto_wear::add_scene_id(&manual_automation.scene_ids, &raw) {
                        Ok(scene_ids) => {
                            let mut next = manual_automation.clone();
                            next.scene_ids = scene_ids;
                            if save_preset_automation(
                                &manual_db,
                                &manual_uid,
                                preset_id,
                                &next,
                                &manual_auto_wear,
                                manual_signals,
                            ) {
                                manual_signals.scene_input.set(String::new());
                            }
                        }
                        Err(error) => manual_signals.error.set(Some(error)),
                    }
                })
                .test_id(&format!(
                    "profile-character-detail-preset-{index}-scene-add"
                ))
                .bg(CARD)
                .border_1()
                .border_color(BORDER),
            ),
    );

    if !preset.automation.scene_ids.is_empty() {
        let mut chips = view().flex_row().flex_wrap().gap_2();
        for scene_id in &preset.automation.scene_ids {
            let remove_db = db.clone();
            let remove_uid = uid.to_owned();
            let scene_to_remove = scene_id.clone();
            let remove_automation = preset.automation.clone();
            let remove_auto_wear = auto_wear.clone();
            let remove_signals = *signals;
            chips = chips.child(
                action_button(format!("移除 {scene_id}"), move || {
                    let mut next = remove_automation.clone();
                    next.scene_ids =
                        auto_wear::remove_scene_id(&remove_automation.scene_ids, &scene_to_remove);
                    save_preset_automation(
                        &remove_db,
                        &remove_uid,
                        preset_id,
                        &next,
                        &remove_auto_wear,
                        remove_signals,
                    );
                })
                .test_id(&format!(
                    "profile-character-detail-preset-{index}-scene-remove-{scene_id}"
                ))
                .bg(CARD)
                .border_1()
                .border_color(BORDER),
            );
        }
        block = block.child(chips);
    }

    block
}

#[expect(
    clippy::too_many_arguments,
    reason = "teammate selection needs the preset character, roster, encyclopedia names, and shared signals"
)]
fn team_condition_editor(
    index: usize,
    db: &LocalDb,
    uid: &str,
    preset: &Preset,
    character: &Character,
    roster: &[Character],
    data: Option<&Data>,
    auto_wear: &AutoWearSession,
    signals: &PresetSignals,
) -> View {
    let owner_name = display_name(character, data);
    let mut block = view()
        .gap_1()
        .child(control_text("队伍条件（完整集合匹配，顺序无关）").font_weight(FontWeight::BOLD))
        .child(muted_text(format!(
            "预设角色「{owner_name}」固定包含在队伍中；最多再选 {} 名队友，未选队友时不限制队伍。",
            auto_wear::MAX_TEAMMATES
        )));

    let preset_id = preset.id;
    let candidates: Vec<&Character> = roster
        .iter()
        .filter(|member| identity(member) != preset.character_guid)
        .collect();
    if candidates.is_empty() {
        block = block.child(muted_text("暂无其他已拥有角色可选为队友"));
    } else {
        let mut buttons = view().flex_row().flex_wrap().gap_2();
        for (member_index, member) in candidates.iter().enumerate() {
            buttons = buttons.child(teammate_toggle_button(
                index,
                member_index,
                db,
                uid,
                preset,
                member,
                data,
                auto_wear,
                signals,
            ));
        }
        block = block.child(buttons);
    }

    if !preset.automation.team_members.is_empty() {
        let clear_db = db.clone();
        let clear_uid = uid.to_owned();
        let clear_automation = preset.automation.clone();
        let clear_auto_wear = auto_wear.clone();
        let clear_signals = *signals;
        block = block.child(
            action_button("清空队友（不限制）", move || {
                let mut next = clear_automation.clone();
                next.team_members.clear();
                save_preset_automation(
                    &clear_db,
                    &clear_uid,
                    preset_id,
                    &next,
                    &clear_auto_wear,
                    clear_signals,
                );
            })
            .test_id(&format!(
                "profile-character-detail-preset-{index}-team-clear"
            ))
            .bg(CARD)
            .border_1()
            .border_color(BORDER),
        );
    }

    block
}

#[expect(
    clippy::too_many_arguments,
    reason = "one teammate toggle button updates the preset automation record and shared signals"
)]
fn teammate_toggle_button(
    index: usize,
    member_index: usize,
    db: &LocalDb,
    uid: &str,
    preset: &Preset,
    member: &Character,
    data: Option<&Data>,
    auto_wear: &AutoWearSession,
    signals: &PresetSignals,
) -> View {
    let member_guid = identity(member);
    let selected = preset
        .automation
        .team_members
        .iter()
        .any(|saved| saved.trim() == member_guid);
    let member_name = display_name(member, data);
    let label = if selected {
        format!("已选：{member_name}")
    } else {
        member_name
    };
    let toggle_db = db.clone();
    let toggle_uid = uid.to_owned();
    let preset_id = preset.id;
    let toggle_char_guid = preset.character_guid.clone();
    let toggle_automation = preset.automation.clone();
    let toggle_auto_wear = auto_wear.clone();
    let toggle_signals = *signals;
    action_button(label, move || {
        match auto_wear::toggle_team_member(
            &toggle_char_guid,
            &toggle_automation.team_members,
            &member_guid,
        ) {
            Ok(team_members) => {
                let mut next = toggle_automation.clone();
                next.team_members = team_members;
                save_preset_automation(
                    &toggle_db,
                    &toggle_uid,
                    preset_id,
                    &next,
                    &toggle_auto_wear,
                    toggle_signals,
                );
            }
            Err(error) => toggle_signals.error.set(Some(error)),
        }
    })
    .test_id(&format!(
        "profile-character-detail-preset-{index}-team-member-{member_index}"
    ))
    .bg(move || if selected { NAV_ACTIVE_BG } else { CARD })
}

fn save_preset_automation(
    db: &LocalDb,
    uid: &str,
    preset_id: i64,
    automation: &Automation,
    auto_wear: &AutoWearSession,
    signals: PresetSignals,
) -> bool {
    match presets::save_automation(db, uid, preset_id, automation) {
        Ok(()) => {
            signals.error.set(None);
            auto_wear.notify_preset_automation_changed();
            true
        }
        Err(error) => {
            signals.error.set(Some(format!(
                "无法保存自动换装配置：{}",
                crate::error_text::local_db(&error)
            )));
            false
        }
    }
}

fn scene_summary(automation: &Automation) -> String {
    if automation.scene_ids.is_empty() {
        "场景条件：不限制".into()
    } else {
        format!("场景条件：{}", automation.scene_ids.join("、"))
    }
}

fn team_summary(
    preset: &Preset,
    character: &Character,
    roster: &[Character],
    data: Option<&Data>,
) -> String {
    let teammates: Vec<String> = preset
        .automation
        .team_members
        .iter()
        .map(|member| member.trim())
        .filter(|member| !member.is_empty() && *member != preset.character_guid.trim())
        .map(|guid| {
            roster
                .iter()
                .find(|member| identity(member) == guid)
                .map_or_else(
                    || "未识别的角色".to_owned(),
                    |member| display_name(member, data),
                )
        })
        .collect();
    if teammates.is_empty() {
        "队伍条件：不限制".into()
    } else {
        format!(
            "队伍条件：{} + {}（完整集合，顺序无关）",
            display_name(character, data),
            teammates.join("、")
        )
    }
}
