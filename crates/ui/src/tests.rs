use crate::{
    components::{
        ConfirmDialogProps, alert_banner, card_surface, confirm_dialog, empty_state, field_row,
        pill_badge, primary_button, progress_bar, reactive_tone_badge, segment_button,
        segmented_control, status_dot, status_strip, styled_input,
    },
    keyboard::{KeyboardFocus, register_button_with_handle},
    tokens::{
        ACCENT, CATEGORY_PALETTE, INK, MUTED_INK, PAPER, PRIMARY_BG, PRIMARY_INK, PROGRESS_TRACK,
        SUBTLE_BADGE_BG, Tone,
    },
};
use nsh_core::{
    ApproxTextEngine, Bounds, Core, EventKind, EventPayload, MountBatch, MountItem, NodeId,
    PayloadValue, Points, ROOT_ID,
    element::Root,
    keymap::{KeyMatch, Keymap, Keystroke},
    prelude::*,
};
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::Arc,
};

struct UiHarness {
    core: Core<ApproxTextEngine>,
    node_test_ids: HashMap<NodeId, String>,
    ids: HashMap<String, NodeId>,
    frames: HashMap<NodeId, Bounds<Points>>,
    parents: HashMap<NodeId, NodeId>,
    attached: HashSet<NodeId>,
    hidden: HashSet<NodeId>,
    keymap: Option<Arc<Keymap>>,
}

impl UiHarness {
    fn open<C: Component<Props = ()>>(width: f32, height: f32) -> Self {
        let mut core = Core::new(ApproxTextEngine, size(px(width), px(height)));
        core.mount_root(&Root::new::<C>(|| ()));
        let mut harness = Self {
            core,
            node_test_ids: HashMap::new(),
            ids: HashMap::new(),
            frames: HashMap::new(),
            parents: HashMap::new(),
            attached: HashSet::new(),
            hidden: HashSet::new(),
            keymap: None,
        };
        harness.sync();
        harness
    }

    fn sync(&mut self) {
        while let Some(batch) = self.core.commit() {
            self.record(batch);
        }
    }

    fn record(&mut self, batch: MountBatch) {
        for item in batch.items {
            match item {
                MountItem::ViewProps { id, props } => {
                    if let Some(test_id) = props.test_id {
                        self.node_test_ids.insert(id, test_id.to_string());
                    } else {
                        self.node_test_ids.remove(&id);
                    }
                }
                MountItem::Insert { parent, child, .. } => {
                    self.parents.insert(child, parent);
                    self.attached.insert(child);
                }
                MountItem::Remove { id } => {
                    self.attached.remove(&id);
                }
                MountItem::Frame { id, frame } => {
                    self.frames.insert(id, frame);
                }
                MountItem::ViewStyle { id, style } => {
                    if style.hidden {
                        self.hidden.insert(id);
                    } else {
                        self.hidden.remove(&id);
                    }
                }
                MountItem::Keymap(keymap) => {
                    self.keymap = Some(keymap);
                }
                MountItem::Delete { id } => {
                    self.frames.remove(&id);
                    self.parents.remove(&id);
                    self.attached.remove(&id);
                    self.hidden.remove(&id);
                    self.node_test_ids.remove(&id);
                }
                _ => {}
            }
        }
        self.ids.clear();
        for (&id, test_id) in &self.node_test_ids {
            if self.attached.contains(&id) && self.is_visible(id) {
                self.ids.insert(test_id.clone(), id);
            }
        }
    }

    fn is_visible(&self, id: NodeId) -> bool {
        let mut current = id;
        loop {
            if self.hidden.contains(&current) {
                return false;
            }
            let Some(parent) = self.parents.get(&current).copied() else {
                return true;
            };
            if !self.attached.contains(&current) {
                return false;
            }
            current = parent;
        }
    }

    fn press(&mut self, test_id: &str) -> Result<(), String> {
        let id = *self
            .ids
            .get(test_id)
            .ok_or_else(|| format!("missing node for test_id {test_id}"))?;
        if !self
            .core
            .component_event(id, EventKind::Press, &EventPayload::None)
        {
            return Err(format!("node {test_id} did not handle press"));
        }
        self.sync();
        Ok(())
    }

    fn press_key(&mut self, key: &str) -> Result<(), String> {
        let keystroke = Keystroke::parse_with(key, false)
            .map_err(|error| format!("invalid keystroke {key}: {error}"))?;
        let keymap = self
            .keymap
            .as_ref()
            .ok_or_else(|| "missing keymap in mounted tree".to_owned())?;
        let binding_id = match keymap.find(keystroke, false, false) {
            KeyMatch::Fire(id) | KeyMatch::Notify(id) => id,
            other => return Err(format!("keystroke {key} did not match binding: {other:?}")),
        };
        let payload = EventPayload::Value(PayloadValue::Number(f64::from(binding_id)));
        if !self
            .core
            .component_event(ROOT_ID, EventKind::KeyCommand, &payload)
        {
            return Err(format!("keystroke {key} was not handled by root"));
        }
        self.sync();
        Ok(())
    }

    fn absolute_frame(&self, test_id: &str) -> Result<Bounds<Points>, String> {
        let id = *self
            .ids
            .get(test_id)
            .ok_or_else(|| format!("missing node for test_id {test_id}"))?;
        let mut frame = *self
            .frames
            .get(&id)
            .ok_or_else(|| format!("missing frame for test_id {test_id}"))?;
        let mut current = id;
        while let Some(parent) = self.parents.get(&current).copied() {
            if let Some(parent_frame) = self.frames.get(&parent) {
                frame.origin.x += parent_frame.origin.x;
                frame.origin.y += parent_frame.origin.y;
            }
            current = parent;
        }
        Ok(frame)
    }

    fn assert_within_viewport(&self, test_id: &str, viewport_width: f32) -> Result<(), String> {
        let frame = self.absolute_frame(test_id)?;
        let right = frame.origin.x.0 + frame.size.width.0;
        if frame.size.width.0 <= 0.0 || frame.size.height.0 <= 0.0 {
            return Err(format!("node {test_id} has non-positive bounds: {frame:?}"));
        }
        if frame.origin.x.0 < -0.5 || right > viewport_width + 1.0 {
            return Err(format!(
                "node {test_id} overflows viewport {viewport_width}: x={}, right={right}",
                frame.origin.x.0
            ));
        }
        Ok(())
    }
}

thread_local! {
    static DIALOG_COUNTS: Cell<(u32, u32)> = const { Cell::new((0, 0)) };
}

#[component]
fn DialogProbe() -> impl IntoElement {
    let _focus = KeyboardFocus::install();
    let open = signal(false);
    let trigger_handle = Rc::new(Cell::new(None));
    let trigger_slot = trigger_handle.clone();
    let (trigger, _) = register_button_with_handle(
        view()
            .test_id("probe-trigger")
            .px_4()
            .py_2()
            .role(AccessibilityRole::Button)
            .child(text("触发弹窗")),
        move |handle| {
            trigger_slot.set(handle);
            open.set(true);
        },
        None,
    );

    view().w_full().h_full().child(trigger).child(when(
        move || open.get(),
        move || {
            confirm_dialog(
                ConfirmDialogProps {
                    dialog_test_id: "probe-dialog",
                    card_test_id: "probe-card",
                    body_test_id: "probe-body",
                    cancel_test_id: "probe-cancel",
                    accept_test_id: "probe-accept",
                    title: "确认执行危险操作？".into(),
                    body: "此操作仅用于验证安全默认焦点与键盘逃逸。".into(),
                    cancel_label: "取消".into(),
                    accept_label: "确认".into(),
                    destructive: true,
                    restore_to: trigger_handle.get(),
                },
                move || {
                    DIALOG_COUNTS.with(|counts| {
                        let (cancel, accept) = counts.get();
                        counts.set((cancel + 1, accept));
                    });
                    open.set(false);
                },
                move || {
                    DIALOG_COUNTS.with(|counts| {
                        let (cancel, accept) = counts.get();
                        counts.set((cancel, accept + 1));
                    });
                    open.set(false);
                },
            )
        },
    ))
}

#[component]
fn ShowcaseProbe() -> impl IntoElement {
    let _focus = KeyboardFocus::install();
    let selected = signal(0_u8);
    let query = signal(String::new());
    view()
        .w_full()
        .p_4()
        .gap_3()
        .child(
            status_strip([
                ("当前状态".into(), "已就绪".into()),
                ("条目数".into(), "42".into()),
            ])
            .test_id("probe-strip"),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(status_dot(8.0, ACCENT).test_id("probe-dot"))
                .child(pill_badge("内置", SUBTLE_BADGE_BG, MUTED_INK).test_id("probe-pill"))
                .child(
                    reactive_tone_badge(
                        move || {
                            if selected.get() == 0 {
                                "运行中"
                            } else {
                                "待机"
                            }
                        },
                        Some("probe-reactive-badge-text"),
                        move || {
                            if selected.get() == 0 {
                                Tone::Accent
                            } else {
                                Tone::Neutral
                            }
                        },
                    )
                    .test_id("probe-reactive-badge"),
                ),
        )
        .child(progress_bar(8.0, PROGRESS_TRACK, ACCENT, move || 0.5).test_id("probe-progress"))
        .child(
            alert_banner(Tone::Warning, "部分资料缺失，已保留离线缓存。").test_id("probe-banner"),
        )
        .child(
            empty_state(
                "尚未选择游戏 UID",
                "先创建一个 UID 数据空间，即可查看关联记录。",
                Some(primary_button("前往创建", || {}).test_id("probe-empty-cta")),
            )
            .test_id("probe-empty"),
        )
        .child(
            card_surface()
                .test_id("probe-card")
                .child(segmented_control([
                    segment_button(
                        "probe-seg-a",
                        "选项一",
                        move || selected.get() == 0,
                        move || selected.set(0),
                    ),
                    segment_button(
                        "probe-seg-b",
                        "选项二",
                        move || selected.get() == 1,
                        move || selected.set(1),
                    ),
                ]))
                .child(
                    field_row(
                        "输入测试",
                        styled_input()
                            .test_id("probe-input")
                            .value(move || query.get())
                            .on_change(move |value: &str| query.set(value.to_owned())),
                        Some("请填写有效标识".into()),
                    )
                    .test_id("probe-field"),
                ),
        )
}

#[test]
fn confirm_dialog_defaults_enter_and_escape_to_cancel_and_traps_tab() -> Result<(), String> {
    DIALOG_COUNTS.with(|counts| counts.set((0, 0)));
    let mut app = UiHarness::open::<DialogProbe>(1040.0, 720.0);

    // Opening the dialog and pressing Enter immediately must cancel, not confirm.
    app.press("probe-trigger")?;
    app.press_key("enter")?;
    assert_eq!(DIALOG_COUNTS.with(Cell::get), (1, 0));
    assert!(!app.ids.contains_key("probe-dialog"));

    // Pressing Escape cancels safely.
    app.press("probe-trigger")?;
    app.press_key("escape")?;
    assert_eq!(DIALOG_COUNTS.with(Cell::get), (2, 0));

    // One Tab moves from Cancel to Accept; Enter then confirms.
    app.press("probe-trigger")?;
    app.press_key("tab")?;
    app.press_key("enter")?;
    assert_eq!(DIALOG_COUNTS.with(Cell::get), (2, 1));

    // Two Tabs inside the modal trap loop back to Cancel without escaping to trigger.
    app.press("probe-trigger")?;
    app.press_key("tab")?;
    app.press_key("tab")?;
    app.press_key("enter")?;
    assert_eq!(DIALOG_COUNTS.with(Cell::get), (3, 1));
    Ok(())
}

#[test]
fn shared_components_fit_wide_and_narrow_viewports() -> Result<(), String> {
    let ids = [
        "probe-strip",
        "probe-dot",
        "probe-pill",
        "probe-reactive-badge",
        "probe-progress",
        "probe-banner",
        "probe-empty",
        "probe-empty-cta",
        "probe-card",
        "probe-seg-a",
        "probe-seg-b",
        "probe-field",
        "probe-input",
    ];
    let mut app = UiHarness::open::<ShowcaseProbe>(1040.0, 720.0);
    for id in ids {
        app.assert_within_viewport(id, 1040.0)?;
    }

    app.core.set_viewport(size(px(480.0), px(600.0)));
    app.sync();
    for id in ids {
        app.assert_within_viewport(id, 480.0)?;
    }
    Ok(())
}

#[test]
fn dual_theme_tokens_keep_foreground_and_background_distinct() {
    assert_ne!(INK.light, PAPER.light);
    assert_ne!(INK.dark, PAPER.dark);
    assert_ne!(PRIMARY_INK.light, PRIMARY_BG.light);
    assert_ne!(PRIMARY_INK.dark, PRIMARY_BG.dark);
    assert_eq!(CATEGORY_PALETTE.len(), 8);
}
