use super::{Character, artifact_name, identity, labeled};
use crate::{
    encyclopedia::{Data, Encyclopedia},
    inventory::{ArtifactEntry, artifact_warehouse, equipped_artifacts, stat_label},
    keyboard::register_input,
    launcher::{MUTED_INK, action_button},
    local_db::LocalDb,
    presets::{self, Preset, PresetDraft, PresetSlotBinding, Slot},
};
use nsh_base::theme;
use nsh_core::element::input;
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

/// Stable signals owned by the roster panel so the editor survives detail rerenders.
#[derive(Clone, Copy)]
pub(in crate::roster) struct PresetSignals {
    editor: Signal<Option<EditorState>>,
    name: Signal<String>,
    confirm_delete: Signal<Option<i64>>,
    error: Signal<Option<String>>,
    revision: Signal<u64>,
}

impl PresetSignals {
    pub(in crate::roster) fn new() -> Self {
        Self {
            editor: signal(None::<EditorState>),
            name: signal(String::new()),
            confirm_delete: signal(None::<i64>),
            error: signal(None::<String>),
            revision: signal(0_u64),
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
    }

    fn update(&self, change: impl FnOnce(&mut EditorState)) {
        let Some(mut state) = self.editor.get_untracked() else {
            return;
        };
        change(&mut state);
        self.editor.set(Some(state));
    }
}

pub(super) fn section(
    db: &LocalDb,
    uid: &str,
    character: &Character,
    encyclopedia: Option<Encyclopedia>,
    writable: bool,
    signals: &PresetSignals,
) -> View {
    let db = db.clone();
    let uid = uid.to_owned();
    let character = character.clone();
    let signals = *signals;
    view()
        .test_id("profile-character-detail-presets")
        .child(dynamic(move || {
            let data = encyclopedia.as_ref().map(Encyclopedia::data);
            render(&db, &uid, &character, data.as_deref(), writable, &signals)
        }))
}

fn render(
    db: &LocalDb,
    uid: &str,
    character: &Character,
    data: Option<&Data>,
    writable: bool,
    signals: &PresetSignals,
) -> View {
    let _ = signals.revision.get();
    let editor = signals.editor.get();
    let confirm_delete = signals.confirm_delete.get();
    let error = signals.error.get();
    let warehouse = artifact_warehouse(db, uid).unwrap_or_default();
    let mut section = view().gap_2().child(
        view()
            .key("profile-preset-header")
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(text("圣遗物预设").font_weight(FontWeight::BOLD))
            .child(create_control(writable, editor.is_some(), signals)),
    );
    if !writable {
        section = section.child(
            view()
                .key("profile-preset-readonly")
                .test_id("profile-character-detail-preset-readonly")
                .child(text(
                    "代理离线或版本不匹配：已有预设仅可浏览，新建、编辑与删除已禁用。",
                ))
                .text_color(MUTED_INK),
        );
    }
    if let Some(error) = error {
        section = section.child(
            view()
                .key("profile-preset-error")
                .test_id("profile-preset-error")
                .child(text(error))
                .text_color(MUTED_INK),
        );
    }
    match presets::list_character_presets(db, uid, &identity(character)) {
        Ok(stored) => {
            if stored.is_empty() && editor.is_none() {
                section = section.child(
                    view()
                        .key("profile-preset-empty")
                        .test_id("profile-character-detail-preset-empty")
                        .gap_1()
                        .child(text("暂无圣遗物预设"))
                        .child(text(
                            "预设会按五件圣遗物保存部位绑定；空位在穿戴时保留该部位当前装备。",
                        )),
                );
            }
            section = section.children(stored.iter().enumerate().map(|(index, preset)| {
                preset_card(
                    index,
                    db,
                    uid,
                    preset,
                    data,
                    writable,
                    confirm_delete == Some(preset.id),
                    &warehouse,
                    signals,
                )
                .key(format!("profile-preset-card-{}", preset.id))
            }));
        }
        Err(error) => {
            section = section.child(text(format!("无法读取圣遗物预设：{error}")));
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

fn create_control(writable: bool, editing: bool, signals: &PresetSignals) -> View {
    if !writable {
        return view()
            .test_id("profile-character-detail-preset-create-disabled")
            .child(text("新建圣遗物预设（代理未连接，只读）"))
            .text_color(MUTED_INK);
    }
    if editing {
        return view();
    }
    let signals = *signals;
    action_button("新建圣遗物预设", move || signals.open_create())
        .test_id("profile-character-detail-preset-create")
        .bg(move || theme().secondary)
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "one preset card owns its bindings, actions, and inline delete confirmation"
)]
fn preset_card(
    index: usize,
    db: &LocalDb,
    uid: &str,
    preset: &Preset,
    data: Option<&Data>,
    writable: bool,
    confirm_delete: bool,
    warehouse: &[ArtifactEntry],
    signals: &PresetSignals,
) -> View {
    let mut card = view()
        .test_id(&format!("profile-character-detail-preset-{index}"))
        .gap_1()
        .p(px(12.0))
        .rounded(px(8.0))
        .bg(move || theme().secondary)
        .child(
            view()
                .test_id(&format!("profile-character-detail-preset-{index}-name"))
                .child(text(preset.name.clone()))
                .font_weight(FontWeight::BOLD),
        )
        .child(labeled(
            &format!("profile-character-detail-preset-{index}-slots"),
            slot_summary(preset, data, warehouse),
        ))
        .child(labeled(
            &format!("profile-character-detail-preset-{index}-automation"),
            if preset.automation.enabled {
                "自动换装：已开启"
            } else {
                "自动换装：未开启"
            },
        ));
    if let Some(result) = &preset.result {
        card = card.child(labeled(
            &format!("profile-character-detail-preset-{index}-result"),
            format!("上次穿戴：{}", result.outcome.label()),
        ));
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
                        .bg(move || theme().background),
                )
                .child(
                    action_button("删除预设", move || {
                        delete_signals.confirm_delete.set(Some(delete_id));
                    })
                    .test_id(&format!("profile-character-detail-preset-{index}-delete"))
                    .bg(move || theme().background),
                ),
        );
    }
    if confirm_delete {
        let confirm_signals = *signals;
        let cancel_signals = *signals;
        let preset_id = preset.id;
        let db = db.clone();
        let uid = uid.to_owned();
        card = card.child(
            view()
                .test_id(&format!(
                    "profile-character-detail-preset-{index}-delete-confirm-prompt"
                ))
                .gap_1()
                .child(text(format!(
                    "确认删除预设「{}」？删除后无法恢复。",
                    preset.name
                )))
                .child(
                    view()
                        .flex_row()
                        .gap_2()
                        .child(
                            action_button("确认删除", move || {
                                match presets::delete_preset(&db, &uid, preset_id) {
                                    Ok(()) => {
                                        if confirm_signals
                                            .editor
                                            .get_untracked()
                                            .and_then(|state| state.preset_id)
                                            == Some(preset_id)
                                        {
                                            confirm_signals.editor.set(None);
                                            confirm_signals.name.set(String::new());
                                        }
                                        confirm_signals.error.set(None);
                                        confirm_signals.confirm_delete.set(None);
                                        confirm_signals.revision.update(|value| *value += 1);
                                    }
                                    Err(error) => {
                                        confirm_signals
                                            .error
                                            .set(Some(format!("无法删除圣遗物预设：{error}")));
                                    }
                                }
                            })
                            .test_id(&format!(
                                "profile-character-detail-preset-{index}-delete-confirm"
                            ))
                            .bg(move || theme().secondary),
                        )
                        .child(
                            action_button("取消删除", move || {
                                cancel_signals.confirm_delete.set(None);
                            })
                            .test_id(&format!(
                                "profile-character-detail-preset-{index}-delete-cancel"
                            ))
                            .bg(move || theme().background),
                        ),
                ),
        );
    }
    card
}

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
        .rounded(px(8.0))
        .bg(move || theme().secondary)
        .child(text(title).font_weight(FontWeight::BOLD))
        .child(
            view().gap_1().child(text("预设名称")).child(register_input(
                input()
                    .test_id("profile-preset-editor-name")
                    .label("预设名称")
                    .placeholder("例如：深渊输出")
                    .h_10()
                    .px_3()
                    .rounded(px(8.0))
                    .bg(move || theme().background)
                    .value(move || name_signals.name.get())
                    .on_change(move |value: &str| {
                        name_signals.name.set(value.to_owned());
                    }),
            )),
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
                .bg(move || theme().background),
            )
            .child(
                action_button("取消编辑", move || cancel_signals.close())
                    .test_id("profile-preset-editor-cancel")
                    .bg(move || theme().background),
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
                    .bg(move || theme().background),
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
                            Err(error) => current_signals
                                .error
                                .set(Some(format!("无法读取当前装备：{error}"))),
                        }
                    })
                    .test_id(&format!("profile-preset-editor-current-{}", slot.key()))
                    .bg(move || theme().background),
                )
                .child(
                    action_button("清空为空位", move || {
                        clear_signals.update(|state| {
                            state.slots.remove(&slot);
                        });
                    })
                    .test_id(&format!("profile-preset-editor-clear-{}", slot.key()))
                    .bg(move || theme().background),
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
        .child(text(if artifacts.is_empty() {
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
                .bg(move || theme().background)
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
                    .bg(move || theme().secondary),
                ),
        );
    }
    view()
        .key("profile-preset-picker")
        .test_id("profile-preset-picker")
        .gap_2()
        .p(px(10.0))
        .rounded(px(8.0))
        .bg(move || theme().secondary)
        .child(
            view()
                .test_id("profile-preset-picker-title")
                .child(text(format!("从仓库选择：{}", slot.label())))
                .font_weight(FontWeight::BOLD),
        )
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
                    .bg(move || theme().background),
                )
                .child(
                    action_button("关闭仓库选择", move || {
                        picker_signals.update(|state| state.picker = None);
                    })
                    .test_id("profile-preset-picker-close")
                    .bg(move || theme().background),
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
    .bg(move || {
        if active {
            theme().accent
        } else {
            theme().background
        }
    })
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
