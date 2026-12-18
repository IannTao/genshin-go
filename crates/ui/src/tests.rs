use crate::{
    components::{
        BadgeTone, ConfirmDialogProps, DisclosureProps, DotSize, IconSize, InputWidth,
        MetricDeltaTone, ProgressSize, ProgressTone, StatusTone, StyledInputProps,
        StyledTooltipProps, TooltipOffset, alert_banner, button, card_button, card_surface,
        circular_avatar, compact_input, confirm_dialog, danger_button, disclosure_section,
        empty_state, field_row, hairline, icon_button, icon_svg, metric_card, metric_card_button,
        path_input, pill_badge, primary_button, profile_stat_row, progress_bar, property_line,
        property_line_tabular, quiet_badge, reactive_primary_button_with, reactive_status_dot,
        reactive_tone_badge, search_input, segment_button, segmented_control, selectable_button,
        status_dot, status_strip, styled_input_with, styled_tooltip, toggle_switch,
        toggle_switch_with, tone_badge, uid_input,
    },
    dialog::{DialogContent, ModalDialogProps, PanelDialogProps, modal_dialog, panel_dialog},
    keyboard::{
        FocusHandle, KeyboardFocus, register_button, register_button_with_handle, with_scope,
    },
    pagination::{
        PageState, PageWindow, PagerLayout, PagerProps, page_count, page_status_text,
        page_status_text_compact, pager,
    },
    tokens::{
        ACCENT, BODY_INK, BUTTON_HOVER_BG, BUTTON_PRESS_BG, CARD, CARD_HOVER_BG, CATEGORY_PALETTE,
        CONTROL, CONTROL_HOVER_BG, DANGER_BG, DANGER_HOVER_BG, DANGER_INK, DANGER_PRESS_BG,
        DANGER_SOLID_BG, DANGER_SOLID_INK, DIALOG_SURFACE, FOCUS_RING, HIGHLIGHT_BADGE_BG,
        HIGHLIGHT_BADGE_INK, INFO_BADGE_BG, INFO_BADGE_INK, INK, MUTED_INK, NAV_ACTIVE_BG,
        NAV_ACTIVE_INK, NAV_HOVER_BG, NEGATIVE_BADGE_BG, NEGATIVE_BADGE_INK, PAPER,
        POSITIVE_BADGE_BG, POSITIVE_BADGE_INK, PRIMARY_BG, PRIMARY_HOVER_BG, PRIMARY_INK,
        PRIMARY_PRESS_BG, PROGRESS_TRACK, RARITY_FIVE_BG, RARITY_FIVE_INK, RARITY_FIVE_SOLID,
        RARITY_FOUR_BG, RARITY_FOUR_INK, RARITY_FOUR_SOLID, RARITY_OTHER_BG, RARITY_OTHER_INK,
        RARITY_THREE_INK, RARITY_THREE_SOLID, SOLID_BADGE_INK, SUBTLE_BADGE_BG, SUBTLE_CELL_BG,
        SURFACE, SWITCH_OFF_THUMB, SWITCH_OFF_TRACK, SWITCH_ON_THUMB, SWITCH_ON_TRACK,
        TABLE_HEADER, TOOLTIP_BG, TOOLTIP_INK, Tone, WARNING_BADGE_BG, WARNING_BADGE_INK,
        WARNING_BG, WARNING_INK,
    },
};
use nsh_core::{
    ApproxTextEngine, Bounds, Color, Core, EventKind, EventPayload, MountBatch, MountItem, NodeId,
    PayloadValue, Points, ROOT_ID,
    color::Rgba,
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
    text_colors: HashMap<NodeId, Color>,
    accessibility_states: HashMap<NodeId, AccessibilityState>,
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
            text_colors: HashMap::new(),
            accessibility_states: HashMap::new(),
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
                    self.accessibility_states
                        .insert(id, props.accessibility.state);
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
                MountItem::Text { id, text, .. } => {
                    if let Some(span) = text.spans.first() {
                        self.text_colors.insert(id, span.style.color);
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
                    self.text_colors.remove(&id);
                    self.accessibility_states.remove(&id);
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

    fn cancel(&mut self, test_id: &str) -> Result<(), String> {
        let id = *self
            .ids
            .get(test_id)
            .ok_or_else(|| format!("missing node for test_id {test_id}"))?;
        if !self
            .core
            .component_event(id, EventKind::RequestClose, &EventPayload::None)
        {
            return Err(format!("node {test_id} did not handle cancel"));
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

thread_local! {
    static DARK_SHOWCASE: Cell<bool> = const { Cell::new(false) };
}

const PROBE_ICON: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\"><circle cx=\"12\" cy=\"12\" r=\"9\"/></svg>";

#[component]
fn ShowcaseProbe() -> impl IntoElement {
    let _focus = KeyboardFocus::install();
    if DARK_SHOWCASE.with(Cell::get) {
        set_color_scheme(Appearance::Dark);
    }
    let selected = signal(0_u8);
    let query = signal(String::new());
    let toggled = signal(false);
    let (switch, _) = toggle_switch_with(
        "probe-toggle",
        "示例开关",
        move || toggled.get(),
        move || toggled.update(|value| *value = !*value),
        || true,
    );
    let (disabled_switch, _) = toggle_switch("probe-toggle-disabled", "禁用开关", || false, || {});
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
                .child(status_dot(DotSize::Medium, StatusTone::Accent).test_id("probe-dot"))
                .child(pill_badge("内置", BadgeTone::Subtle).test_id("probe-pill"))
                .child(quiet_badge("中性").test_id("probe-quiet-badge"))
                .child(tone_badge("警告", Tone::Warning).test_id("probe-tone-badge"))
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
        .child(
            progress_bar(move || 0.5, ProgressTone::Accent, ProgressSize::Regular)
                .test_id("probe-progress"),
        )
        .child(alert_banner(Tone::Danger, "任务失败，请稍后重试。").test_id("probe-danger-banner"))
        .child(
            empty_state(
                "尚未选择游戏 UID",
                "先创建一个 UID 数据空间，即可查看关联记录。",
                Some(primary_button("前往创建", || {}).test_id("probe-empty-cta")),
            )
            .test_id("probe-empty"),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(button("标准按钮", || {}).test_id("probe-button"))
                .child(danger_button("危险操作", || {}).test_id("probe-danger-button"))
                .child(
                    button("带提示", || {})
                        .test_id("probe-tooltip-button")
                        .tooltip(styled_tooltip(
                            StyledTooltipProps::new(Placement::Top).offset(TooltipOffset::Loose),
                            "提示文字",
                        )),
                )
                .child(icon_button(
                    "probe-icon-button",
                    || "示例图标",
                    AccessibilityState::default,
                    || PROBE_ICON,
                    || {},
                ))
                .child(icon_svg(PROBE_ICON, IconSize::Small).test_id("probe-icon")),
        )
        .child(
            card_button(|| {})
                .test_id("probe-card-button")
                .child(text("可点击卡片").text_size(px(13.0))),
        )
        .child(hairline().test_id("probe-hairline"))
        .child(
            view()
                .gap_1()
                .child(property_line("UID", "123456789").test_id("probe-property"))
                .child(property_line_tabular("版本", "7.2.0").test_id("probe-property-tabular")),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(switch)
                .child(
                    text(move || if toggled.get() { "开" } else { "关" })
                        .test_id("probe-toggle-state")
                        .text_size(px(13.0)),
                )
                .child(disabled_switch),
        )
        .child(selectable_button(
            "probe-selectable",
            "筛选项",
            move || selected.get() == 0,
            move || selected.set(0),
        ))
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
                        styled_input_with(StyledInputProps {
                            invalid: true,
                            disabled: false,
                            width: InputWidth::Standard,
                        })
                        .test_id("probe-input")
                        .value(move || query.get())
                        .on_change(move |value: &str| query.set(value.to_owned())),
                        Some("请填写有效标识".into()),
                    )
                    .test_id("probe-field"),
                )
                .child(
                    styled_input_with(StyledInputProps {
                        invalid: false,
                        disabled: true,
                        width: InputWidth::Standard,
                    })
                    .test_id("probe-input-disabled")
                    .value("不可编辑"),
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

    // Pressing Escape cancels safely through the native dialog request exactly once.
    app.press("probe-trigger")?;
    app.cancel("probe-dialog")?;
    assert_eq!(DIALOG_COUNTS.with(Cell::get), (2, 0));
    assert!(!app.ids.contains_key("probe-dialog"));

    // Closing restores the trigger's focus: Enter opens the dialog again.
    app.press_key("enter")?;
    assert!(app.ids.contains_key("probe-dialog"));
    app.cancel("probe-dialog")?;
    assert_eq!(DIALOG_COUNTS.with(Cell::get), (3, 0));

    // One Tab moves from Cancel to Accept; Enter then confirms.
    app.press("probe-trigger")?;
    app.press_key("tab")?;
    app.press_key("enter")?;
    assert_eq!(DIALOG_COUNTS.with(Cell::get), (3, 1));

    // Shift+Tab wraps backward from Cancel to Accept; Enter confirms.
    app.press("probe-trigger")?;
    app.press_key("shift+tab")?;
    app.press_key("enter")?;
    assert_eq!(DIALOG_COUNTS.with(Cell::get), (3, 2));

    // Two Tabs inside the modal trap loop back to Cancel without escaping to trigger.
    app.press("probe-trigger")?;
    app.press_key("tab")?;
    app.press_key("tab")?;
    app.press_key("enter")?;
    assert_eq!(DIALOG_COUNTS.with(Cell::get), (4, 2));
    Ok(())
}

#[test]
fn shared_components_fit_wide_and_narrow_viewports() -> Result<(), String> {
    let ids = [
        "probe-strip",
        "probe-dot",
        "probe-pill",
        "probe-quiet-badge",
        "probe-tone-badge",
        "probe-reactive-badge",
        "probe-progress",
        "probe-danger-banner",
        "probe-empty",
        "probe-empty-cta",
        "probe-button",
        "probe-danger-button",
        "probe-tooltip-button",
        "probe-icon-button",
        "probe-icon",
        "probe-card-button",
        "probe-hairline",
        "probe-property",
        "probe-property-tabular",
        "probe-toggle",
        "probe-toggle-disabled",
        "probe-toggle-state",
        "probe-selectable",
        "probe-card",
        "probe-seg-a",
        "probe-seg-b",
        "probe-field",
        "probe-input",
        "probe-input-disabled",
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
fn shared_components_render_in_the_dark_theme() -> Result<(), String> {
    DARK_SHOWCASE.with(|flag| flag.set(true));
    let result = (|| {
        let app = UiHarness::open::<ShowcaseProbe>(1040.0, 720.0);
        for id in [
            "probe-strip",
            "probe-pill",
            "probe-progress",
            "probe-card",
            "probe-seg-a",
            "probe-toggle",
        ] {
            app.assert_within_viewport(id, 1040.0)?;
        }
        Ok(())
    })();
    DARK_SHOWCASE.with(|flag| flag.set(false));
    result
}

#[test]
#[expect(
    clippy::assertions_on_constants,
    reason = "these assertions pin the motion budget constants themselves"
)]
fn motion_tokens_stay_within_the_desktop_budget() {
    use crate::motion;
    assert!(motion::MICRO_MS <= 120.0);
    assert!((100.0..=160.0).contains(&motion::PRESS_MS));
    assert!((motion::PRESS_SCALE - 0.97).abs() < f32::EPSILON);
    assert!(motion::ICON_PRESS_SCALE < motion::PRESS_SCALE);
    assert!((200.0..=350.0).contains(&motion::DIALOG_ENTER_MS));
    assert!(motion::DIALOG_EXIT_MS < motion::DIALOG_ENTER_MS);
    assert!(motion::DIALOG_ENTER_SCALE > 0.9 && motion::DIALOG_ENTER_SCALE < 1.0);
    assert!(motion::LAYOUT_MS <= 200.0);
    assert!(motion::TOOLTIP_FIRST_DELAY_MS >= 150.0);
    assert!(motion::TOOLTIP_EXIT_MS < 150.0);
}

#[test]
fn dual_theme_tokens_keep_foreground_and_background_distinct() {
    assert_ne!(INK.light, PAPER.light);
    assert_ne!(INK.dark, PAPER.dark);
    assert_ne!(PRIMARY_INK.light, PRIMARY_BG.light);
    assert_ne!(PRIMARY_INK.dark, PRIMARY_BG.dark);
    assert_eq!(CATEGORY_PALETTE.len(), 8);
}

fn relative_luminance(color: Hsla) -> f32 {
    fn linear(channel: f32) -> f32 {
        if channel <= 0.040_45 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    }
    let Rgba { r, g, b, .. } = color.to_rgb();
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

fn contrast_ratio(foreground: AdaptiveColor, background: AdaptiveColor, dark: bool) -> f32 {
    let (foreground, background) = if dark {
        (foreground.dark, background.dark)
    } else {
        (foreground.light, background.light)
    };
    let foreground = relative_luminance(foreground);
    let background = relative_luminance(background);
    let (lighter, darker) = if foreground > background {
        (foreground, background)
    } else {
        (background, foreground)
    };
    (lighter + 0.05) / (darker + 0.05)
}

fn assert_min_contrast(
    label: &str,
    foreground: AdaptiveColor,
    background: AdaptiveColor,
    min_ratio: f32,
) {
    for (theme, dark) in [("浅色", false), ("深色", true)] {
        let ratio = contrast_ratio(foreground, background, dark);
        assert!(
            ratio >= min_ratio,
            "{theme}主题「{label}」对比度 {ratio:.2}:1 低于 WCAG {min_ratio:.1}:1"
        );
    }
}

#[test]
fn dual_theme_text_and_badge_tokens_meet_wcag_aa_contrast() {
    let pairs: [(&str, AdaptiveColor, AdaptiveColor); 48] = [
        ("正文/卡片", INK, CARD),
        ("正文/画布", INK, PAPER),
        ("正文/顶侧栏", INK, SURFACE),
        ("辅助正文/画布", BODY_INK, PAPER),
        ("辅助正文/卡片", BODY_INK, CARD),
        ("弱化文本/画布", MUTED_INK, PAPER),
        ("弱化文本/卡片", MUTED_INK, CARD),
        ("弱化文本/顶侧栏", MUTED_INK, SURFACE),
        ("弱化文本/轻控件", MUTED_INK, CONTROL),
        ("弱化文本/表头", MUTED_INK, TABLE_HEADER),
        ("导航选中", NAV_ACTIVE_INK, NAV_ACTIVE_BG),
        ("强调文字/卡片", ACCENT, CARD),
        ("强调文字/画布", ACCENT, PAPER),
        ("导航悬停", INK, NAV_HOVER_BG),
        ("控件悬停", INK, CONTROL_HOVER_BG),
        ("提示框", TOOLTIP_INK, TOOLTIP_BG),
        ("弹窗标题", INK, DIALOG_SURFACE),
        ("弹窗正文", BODY_INK, DIALOG_SURFACE),
        ("弹窗次级文字", MUTED_INK, DIALOG_SURFACE),
        ("弹窗细格", INK, SUBTLE_CELL_BG),
        ("紧凑输入框占位", MUTED_INK, SUBTLE_CELL_BG),
        ("主按钮", PRIMARY_INK, PRIMARY_BG),
        ("主按钮悬停", PRIMARY_INK, PRIMARY_HOVER_BG),
        ("主按钮按压", PRIMARY_INK, PRIMARY_PRESS_BG),
        ("次按钮悬停", INK, BUTTON_HOVER_BG),
        ("次按钮按压", INK, BUTTON_PRESS_BG),
        ("可点击卡片悬停", INK, CARD_HOVER_BG),
        ("危险按钮", DANGER_SOLID_INK, DANGER_SOLID_BG),
        ("危险按钮悬停", DANGER_SOLID_INK, DANGER_HOVER_BG),
        ("危险按钮按压", DANGER_SOLID_INK, DANGER_PRESS_BG),
        ("警告横幅", WARNING_INK, WARNING_BG),
        ("危险横幅", DANGER_INK, DANGER_BG),
        ("危险文字/卡片", DANGER_INK, CARD),
        ("危险文字/画布", DANGER_INK, PAPER),
        ("三星稀有度文字", RARITY_THREE_INK, CARD),
        ("五星实心徽标", SOLID_BADGE_INK, RARITY_FIVE_SOLID),
        ("四星实心徽标", SOLID_BADGE_INK, RARITY_FOUR_SOLID),
        ("三星实心徽标", SOLID_BADGE_INK, RARITY_THREE_SOLID),
        ("正向徽标", POSITIVE_BADGE_INK, POSITIVE_BADGE_BG),
        ("负向徽标", NEGATIVE_BADGE_INK, NEGATIVE_BADGE_BG),
        ("警告徽标", WARNING_BADGE_INK, WARNING_BADGE_BG),
        ("信息徽标", INFO_BADGE_INK, INFO_BADGE_BG),
        ("高亮徽标", HIGHLIGHT_BADGE_INK, HIGHLIGHT_BADGE_BG),
        ("五星徽标", RARITY_FIVE_INK, RARITY_FIVE_BG),
        ("四星徽标", RARITY_FOUR_INK, RARITY_FOUR_BG),
        ("其他稀有度徽标", RARITY_OTHER_INK, RARITY_OTHER_BG),
        ("弱化徽标", MUTED_INK, SUBTLE_BADGE_BG),
        ("正向增量/卡片", POSITIVE_BADGE_INK, CARD),
    ];
    for (label, foreground, background) in pairs {
        assert_min_contrast(label, foreground, background, 4.5);
    }

    for (label, tone) in [
        ("Tone::Neutral", Tone::Neutral),
        ("Tone::Accent", Tone::Accent),
        ("Tone::Warning", Tone::Warning),
        ("Tone::Danger", Tone::Danger),
    ] {
        let (background, _, foreground) = tone.colors();
        assert_min_contrast(label, foreground, background, 4.5);
        let (banner_surface, _, banner_ink) = tone.banner_colors();
        assert_min_contrast(&format!("{label} banner"), banner_ink, banner_surface, 4.5);
    }

    for (label, tone) in [
        ("BadgeTone::Neutral", BadgeTone::Neutral),
        ("BadgeTone::Subtle", BadgeTone::Subtle),
        ("BadgeTone::Accent", BadgeTone::Accent),
        ("BadgeTone::Warning", BadgeTone::Warning),
        ("BadgeTone::Danger", BadgeTone::Danger),
        ("BadgeTone::Positive", BadgeTone::Positive),
        ("BadgeTone::Negative", BadgeTone::Negative),
        ("BadgeTone::Info", BadgeTone::Info),
        ("BadgeTone::Highlight", BadgeTone::Highlight),
        ("BadgeTone::RarityFive", BadgeTone::RarityFive),
        ("BadgeTone::RarityFour", BadgeTone::RarityFour),
        ("BadgeTone::RarityOther", BadgeTone::RarityOther),
    ] {
        let (background, foreground) = tone.colors();
        assert_min_contrast(label, foreground, background, 4.5);
    }

    for (index, background) in CATEGORY_PALETTE.into_iter().enumerate() {
        assert_min_contrast(
            &format!("合辑色板[{index}]"),
            SOLID_BADGE_INK,
            background,
            4.5,
        );
    }
}

#[test]
fn dual_theme_non_text_ui_controls_meet_wcag_contrast() {
    let pairs: [(&str, AdaptiveColor, AdaptiveColor); 27] = [
        ("焦点环/画布", FOCUS_RING, PAPER),
        ("焦点环/顶侧栏", FOCUS_RING, SURFACE),
        ("焦点环/卡片", FOCUS_RING, CARD),
        ("焦点环/轻控件", FOCUS_RING, CONTROL),
        ("焦点环/导航选中底", FOCUS_RING, NAV_ACTIVE_BG),
        ("开关开启轨/卡片", SWITCH_ON_TRACK, CARD),
        ("开关开启轨/顶侧栏", SWITCH_ON_TRACK, SURFACE),
        ("开关开启拇指/开启轨", SWITCH_ON_THUMB, SWITCH_ON_TRACK),
        ("开关关闭轨/卡片", SWITCH_OFF_TRACK, CARD),
        ("开关关闭轨/顶侧栏", SWITCH_OFF_TRACK, SURFACE),
        ("开关关闭拇指/关闭轨", SWITCH_OFF_THUMB, SWITCH_OFF_TRACK),
        ("进度条强调/轨道", ACCENT, PROGRESS_TRACK),
        ("进度条警告/轨道", WARNING_BADGE_INK, PROGRESS_TRACK),
        ("进度条危险/轨道", DANGER_INK, PROGRESS_TRACK),
        ("进度条中性/轨道", MUTED_INK, PROGRESS_TRACK),
        ("状态点强调/卡片", ACCENT, CARD),
        ("状态点强调/画布", ACCENT, PAPER),
        ("状态点警告/卡片", WARNING_BADGE_INK, CARD),
        ("状态点警告/画布", WARNING_BADGE_INK, PAPER),
        ("状态点危险/卡片", DANGER_INK, CARD),
        ("状态点危险/画布", DANGER_INK, PAPER),
        ("状态点中性/卡片", MUTED_INK, CARD),
        ("状态点中性/画布", MUTED_INK, PAPER),
        ("状态点正向/卡片", POSITIVE_BADGE_INK, CARD),
        ("状态点正向/画布", POSITIVE_BADGE_INK, PAPER),
        ("状态点负向/卡片", NEGATIVE_BADGE_INK, CARD),
        ("状态点负向/画布", NEGATIVE_BADGE_INK, PAPER),
    ];
    for (label, foreground, background) in pairs {
        assert_min_contrast(label, foreground, background, 3.0);
    }
}

thread_local! {
    static PROBE_PRESSES: Cell<(u32, u32, u32)> = const { Cell::new((0, 0, 0)) };
}

#[component]
fn KeyboardProbe() -> impl IntoElement {
    let _focus = KeyboardFocus::install();
    let hidden_scope = signal(false);
    let visible = register_button(
        view()
            .test_id("probe-visible-button")
            .px_4()
            .py_2()
            .role(AccessibilityRole::Button)
            .child(text("可见操作")),
        Rc::new(|| {
            PROBE_PRESSES.with(|presses| {
                let (hidden, visible, disabled) = presses.get();
                presses.set((hidden, visible + 1, disabled));
            });
        }),
        None,
    )
    .0;
    let disabled = register_button(
        view()
            .test_id("probe-disabled-button")
            .px_4()
            .py_2()
            .role(AccessibilityRole::Button)
            .child(text("禁用操作")),
        Rc::new(|| {
            PROBE_PRESSES.with(|presses| {
                let (hidden, visible, disabled) = presses.get();
                presses.set((hidden, visible, disabled + 1));
            });
        }),
        Some(Rc::new(|| false)),
    )
    .0;
    view()
        .w_full()
        .gap_2()
        .child(with_scope(
            move || hidden_scope.get(),
            move || {
                register_button(
                    view()
                        .test_id("probe-hidden-button")
                        .px_4()
                        .py_2()
                        .role(AccessibilityRole::Button)
                        .child(text("不可见操作")),
                    Rc::new(|| {
                        PROBE_PRESSES.with(|presses| {
                            let (hidden, visible, disabled) = presses.get();
                            presses.set((hidden + 1, visible, disabled));
                        });
                    }),
                    None,
                )
                .0
            },
        ))
        .child(visible)
        .child(disabled)
}

#[test]
fn hidden_and_disabled_buttons_stay_out_of_pointer_and_tab_activation() -> Result<(), String> {
    PROBE_PRESSES.with(|presses| presses.set((0, 0, 0)));
    let mut app = UiHarness::open::<KeyboardProbe>(1040.0, 720.0);

    app.press("probe-hidden-button")?;
    assert_eq!(PROBE_PRESSES.with(Cell::get), (1, 0, 0));

    app.press("probe-disabled-button")?;
    assert_eq!(PROBE_PRESSES.with(Cell::get), (1, 0, 0));

    app.press_key("tab")?;
    app.press_key("enter")?;
    assert_eq!(
        PROBE_PRESSES.with(Cell::get),
        (1, 1, 0),
        "Tab must skip the hidden scope and the disabled button"
    );

    app.press_key("tab")?;
    app.press_key("enter")?;
    assert_eq!(
        PROBE_PRESSES.with(Cell::get),
        (1, 2, 0),
        "the Tab cycle must wrap between active stops without reaching hidden or disabled buttons"
    );
    Ok(())
}

thread_local! {
    static ROVING_STATE: Cell<u8> = const { Cell::new(0) };
    static TOGGLE_STATE: Cell<bool> = const { Cell::new(false) };
    static DISABLED_TOGGLE_STATE: Cell<bool> = const { Cell::new(false) };
}

#[component]
fn RovingProbe() -> impl IntoElement {
    let _focus = KeyboardFocus::install();
    let tab = signal(0_u8);
    view()
        .p_4()
        .gap_2()
        .child(segmented_control([
            segment_button(
                "probe-roving-a",
                "第一项",
                move || tab.get() == 0,
                move || {
                    tab.set(0);
                    ROVING_STATE.with(|state| state.set(0));
                },
            ),
            segment_button(
                "probe-roving-b",
                "第二项",
                move || tab.get() == 1,
                move || {
                    tab.set(1);
                    ROVING_STATE.with(|state| state.set(1));
                },
            ),
        ]))
        .child(
            text(move || if tab.get() == 0 { "0" } else { "1" })
                .test_id("probe-roving-state")
                .text_size(px(13.0)),
        )
}

#[test]
fn segmented_control_moves_focus_with_arrow_keys() -> Result<(), String> {
    ROVING_STATE.with(|state| state.set(0));
    let mut app = UiHarness::open::<RovingProbe>(1040.0, 720.0);
    app.press_key("tab")?;
    app.press_key("right")?;
    app.press_key("enter")?;
    assert_eq!(ROVING_STATE.with(Cell::get), 1);
    app.press_key("left")?;
    app.press_key("enter")?;
    assert_eq!(ROVING_STATE.with(Cell::get), 0);
    Ok(())
}

#[component]
fn ToggleProbe() -> impl IntoElement {
    let _focus = KeyboardFocus::install();
    let checked = signal(false);
    let (switch, _) = toggle_switch(
        "probe-switch",
        "示例开关",
        move || checked.get(),
        move || {
            checked.update(|value| *value = !*value);
            TOGGLE_STATE.with(|state| state.set(checked.get_untracked()));
        },
    );
    let disabled = signal(false);
    let (disabled_switch, _) = toggle_switch_with(
        "probe-switch-disabled",
        "禁用开关",
        move || disabled.get(),
        move || {
            disabled.update(|value| *value = !*value);
            DISABLED_TOGGLE_STATE.with(|state| state.set(disabled.get_untracked()));
        },
        || false,
    );
    view()
        .p_4()
        .gap_2()
        .child(
            text(move || if checked.get() { "开" } else { "关" })
                .test_id("probe-switch-state")
                .text_size(px(13.0)),
        )
        .child(
            text(move || if disabled.get() { "开" } else { "关" })
                .test_id("probe-switch-disabled-state")
                .text_size(px(13.0)),
        )
        .child(switch)
        .child(disabled_switch)
}

#[test]
fn toggle_switch_presses_only_while_enabled() -> Result<(), String> {
    TOGGLE_STATE.with(|state| state.set(false));
    DISABLED_TOGGLE_STATE.with(|state| state.set(false));
    let mut app = UiHarness::open::<ToggleProbe>(1040.0, 720.0);
    app.press("probe-switch")?;
    assert!(TOGGLE_STATE.with(Cell::get));
    app.press("probe-switch")?;
    assert!(!TOGGLE_STATE.with(Cell::get));

    app.press("probe-switch-disabled")?;
    assert!(!DISABLED_TOGGLE_STATE.with(Cell::get));
    app.press_key("tab")?;
    app.press_key("enter")?;
    assert!(
        !DISABLED_TOGGLE_STATE.with(Cell::get),
        "a disabled switch stays out of the keyboard path"
    );
    Ok(())
}

thread_local! {
    static SAFE_MODAL_COUNTS: Cell<(u32, u32)> = const { Cell::new((0, 0)) };
    static SAFE_PANEL_COUNTS: Cell<(u32, u32)> = const { Cell::new((0, 0)) };
}

#[component]
fn SafeModalProbe() -> impl IntoElement {
    let _focus = KeyboardFocus::install();
    let open = signal(false);
    let trigger_handle = Rc::new(Cell::new(None::<FocusHandle>));
    let trigger_slot = trigger_handle.clone();
    let (trigger, _) = register_button_with_handle(
        view()
            .test_id("probe-modal-trigger")
            .px_4()
            .py_2()
            .role(AccessibilityRole::Button)
            .child(text("打开导入弹窗")),
        move |handle| {
            trigger_slot.set(handle);
            open.set(true);
        },
        None,
    );
    view().w_full().h_full().child(trigger).child(when(
        move || open.get(),
        move || {
            let cancel_open = open;
            let confirm_open = open;
            modal_dialog(
                ModalDialogProps {
                    dialog_test_id: "probe-modal",
                    card_test_id: "probe-modal-card",
                    title: "导入测试".into(),
                    cancel_test_id: "probe-modal-cancel",
                    cancel_label: "取消".into(),
                    max_width: 440.0,
                    restore_to: trigger_handle.get(),
                },
                move || {
                    SAFE_MODAL_COUNTS.with(|counts| {
                        let (cancel, confirm) = counts.get();
                        counts.set((cancel + 1, confirm));
                    });
                    cancel_open.set(false);
                },
                move || {
                    DialogContent::new(
                        view().test_id("probe-modal-body").child(text("弹窗正文")),
                        vec![
                            button("确认", move || {
                                SAFE_MODAL_COUNTS.with(|counts| {
                                    let (cancel, confirm) = counts.get();
                                    counts.set((cancel, confirm + 1));
                                });
                                confirm_open.set(false);
                            })
                            .test_id("probe-modal-confirm"),
                        ],
                    )
                },
            )
        },
    ))
}

#[component]
fn SafePanelProbe() -> impl IntoElement {
    let _focus = KeyboardFocus::install();
    panel_dialog(
        PanelDialogProps {
            test_id: "probe-panel",
            title: "导入面板".into(),
            cancel_test_id: "probe-panel-cancel",
            cancel_label: "取消导入".into(),
        },
        || {
            SAFE_PANEL_COUNTS.with(|counts| {
                let (cancel, confirm) = counts.get();
                counts.set((cancel + 1, confirm));
            });
        },
        || {
            DialogContent::new(
                view().child(text("面板正文")),
                vec![
                    button("确认", || {
                        SAFE_PANEL_COUNTS.with(|counts| {
                            let (cancel, confirm) = counts.get();
                            counts.set((cancel, confirm + 1));
                        });
                    })
                    .test_id("probe-panel-confirm"),
                ],
            )
        },
    )
}

#[test]
fn page_window_clamps_pages_and_slices_into_bounds() {
    assert_eq!(page_count(0, 10), 1);
    assert_eq!(page_count(21, 10), 3);
    assert_eq!(page_count(10, 0), 1);

    let window = PageWindow::new(25, 10, 99);
    assert_eq!(
        (window.index, window.pages, window.start, window.end),
        (2, 3, 20, 25)
    );
    assert_eq!(page_status_text(window), "第 3 / 3 页");
    assert_eq!(page_status_text_compact(window), "第 3/3 页");
    assert_eq!(window.previous(), Some(1));
    assert_eq!(window.next(), None);
    let items = (0..25).collect::<Vec<_>>();
    assert_eq!(window.slice(&items), &[20, 21, 22, 23, 24]);

    let empty = PageWindow::new(0, 10, 3);
    assert_eq!(
        (empty.index, empty.pages, empty.start, empty.end),
        (0, 1, 0, 0)
    );
    assert_eq!(empty.slice::<u8>(&[]), &[] as &[u8]);
    assert_eq!(empty.previous(), None);
    assert_eq!(empty.next(), None);
}

#[test]
fn pager_clamps_pages_resets_filters_and_activates_by_keyboard() -> Result<(), String> {
    let mut app = UiHarness::open::<PagerProbe>(1040.0, 720.0);
    assert!(app.ids.contains_key("probe-pager-state-1-3"));

    app.press_key("tab")?;
    app.press_key("enter")?;
    assert!(app.ids.contains_key("probe-pager-state-0-3"));

    app.press_key("tab")?;
    app.press_key("enter")?;
    assert!(app.ids.contains_key("probe-pager-state-1-3"));

    app.press("probe-filter")?;
    assert!(app.ids.contains_key("probe-pager-state-0-4"));
    app.press("probe-pager-next")?;
    assert!(app.ids.contains_key("probe-pager-state-1-4"));
    app.press("probe-shrink")?;
    assert!(
        app.ids.contains_key("probe-pager-state-0-1"),
        "a shrunken result set must clamp the stored page"
    );
    Ok(())
}

#[test]
fn safe_modal_defaults_enter_to_cancel_traps_tab_and_escapes_safely() -> Result<(), String> {
    SAFE_MODAL_COUNTS.with(|counts| counts.set((0, 0)));
    let mut app = UiHarness::open::<SafeModalProbe>(1040.0, 720.0);

    app.press("probe-modal-trigger")?;
    assert!(app.ids.contains_key("probe-modal"));
    assert!(app.ids.contains_key("probe-modal-card"));
    assert!(app.ids.contains_key("probe-modal-body"));

    app.press_key("enter")?;
    assert_eq!(SAFE_MODAL_COUNTS.with(Cell::get), (1, 0));
    assert!(!app.ids.contains_key("probe-modal"));

    app.press_key("enter")?;
    assert!(app.ids.contains_key("probe-modal"));

    app.press_key("tab")?;
    app.press_key("tab")?;
    app.press_key("enter")?;
    assert_eq!(
        SAFE_MODAL_COUNTS.with(Cell::get),
        (2, 0),
        "tab must wrap inside the dialog instead of reaching the page and confirming"
    );
    assert!(!app.ids.contains_key("probe-modal"));

    app.press_key("enter")?;
    assert!(app.ids.contains_key("probe-modal"));
    app.press_key("escape")?;
    assert_eq!(SAFE_MODAL_COUNTS.with(Cell::get), (3, 0));
    assert!(!app.ids.contains_key("probe-modal"));
    Ok(())
}

#[test]
fn safe_panel_cancels_by_escape_and_registered_buttons() -> Result<(), String> {
    SAFE_PANEL_COUNTS.with(|counts| counts.set((0, 0)));
    let mut app = UiHarness::open::<SafePanelProbe>(1040.0, 720.0);
    assert!(app.ids.contains_key("probe-panel"));

    app.press_key("escape")?;
    assert_eq!(SAFE_PANEL_COUNTS.with(Cell::get), (1, 0));

    app.press("probe-panel-cancel")?;
    assert_eq!(SAFE_PANEL_COUNTS.with(Cell::get), (2, 0));

    app.press("probe-panel-confirm")?;
    assert_eq!(SAFE_PANEL_COUNTS.with(Cell::get), (2, 1));
    Ok(())
}

#[component]
fn PagerProbe() -> impl IntoElement {
    let _focus = KeyboardFocus::install();
    let total = signal(25_usize);
    let page = PageState::new();
    page.set(1);
    view()
        .p_4()
        .gap_2()
        .child(dynamic(move || {
            let window = page.window(total.get(), 10);
            view()
                .child(
                    view()
                        .test_id(&format!(
                            "probe-pager-state-{}-{}",
                            window.index, window.pages
                        ))
                        .w(px(0.0))
                        .h(px(0.0)),
                )
                .child(pager(
                    &PagerProps::new(window)
                        .id_prefix("probe-pager")
                        .layout(PagerLayout::Inline),
                    move |target| page.set(target),
                ))
        }))
        .child(button("缩小结果", move || total.set(3)).test_id("probe-shrink"))
        .child(
            button("重置筛选", move || {
                total.set(35);
                page.reset();
            })
            .test_id("probe-filter"),
        )
}

#[component]
fn PokaYokeProbe() -> impl IntoElement {
    let _focus = KeyboardFocus::install();
    if DARK_SHOWCASE.with(Cell::get) {
        set_color_scheme(Appearance::Dark);
    } else {
        set_color_scheme(Appearance::Light);
    }
    let selected = signal(0_u8);
    let reactive = signal(false);
    let (primary_btn, _) = reactive_primary_button_with(
        move || {
            if reactive.get() {
                "启动中"
            } else {
                "启动游戏"
            }
        },
        || {},
        None,
    );
    card_surface()
        .test_id("poka-card")
        .child(primary_btn.test_id("poka-primary"))
        .child(button("紧凑按钮", || {}).test_id("poka-button"))
        .child(
            segmented_control([
                segment_button(
                    "poka-seg-a",
                    "A",
                    move || selected.get() == 0,
                    move || selected.set(0),
                ),
                segment_button(
                    "poka-seg-b",
                    "B",
                    move || selected.get() == 1,
                    move || selected.set(1),
                ),
            ])
            .test_id("poka-seg"),
        )
        .child(search_input().test_id("poka-search"))
        .child(uid_input().test_id("poka-uid"))
        .child(path_input().test_id("poka-path"))
        .child(compact_input().test_id("poka-compact"))
        .child(alert_banner(Tone::Neutral, "状态提示横幅").test_id("poka-banner"))
        .child(disclosure_section(
            DisclosureProps {
                toggle_test_id: "poka-disclosure-toggle",
                content_test_id: "poka-disclosure-content",
                title: "明细记录".into(),
                summary: Some("共 5 条".into()),
                default_open: false,
            },
            || button("内部操作", || {}).test_id("poka-disclosure-inner"),
        ))
}

#[test]
fn card_surface_prevents_button_and_input_stretching_across_wide_containers() -> Result<(), String>
{
    let app = UiHarness::open::<PokaYokeProbe>(1200.0, 800.0);
    let card_w = app.absolute_frame("poka-card")?.size.width.0;
    assert!(card_w > 1100.0);
    assert!(app.absolute_frame("poka-button")?.size.width.0 < 200.0);
    assert!(app.absolute_frame("poka-primary")?.size.width.0 < 200.0);
    assert!(app.absolute_frame("poka-seg")?.size.width.0 < 200.0);
    assert!(app.absolute_frame("poka-search")?.size.width.0 <= 320.5);
    assert!(app.absolute_frame("poka-uid")?.size.width.0 <= 220.5);
    assert!(app.absolute_frame("poka-path")?.size.width.0 <= 520.5);
    assert!(app.absolute_frame("poka-compact")?.size.width.0 <= 120.5);
    assert!(app.absolute_frame("poka-banner")?.size.width.0 > 1000.0);

    let narrow = UiHarness::open::<PokaYokeProbe>(260.0, 600.0);
    for id in ["poka-search", "poka-uid", "poka-path", "poka-compact"] {
        narrow.assert_within_viewport(id, 260.0)?;
    }
    Ok(())
}

#[test]
fn reactive_primary_button_keeps_contrast_ink_in_both_themes() -> Result<(), String> {
    for (dark, expected_ink) in [(false, PRIMARY_INK.light), (true, PRIMARY_INK.dark)] {
        DARK_SHOWCASE.with(|flag| flag.set(dark));
        let result = (|| {
            let app = UiHarness::open::<PokaYokeProbe>(1040.0, 720.0);
            let btn_id = *app.ids.get("poka-primary").ok_or("missing poka-primary")?;
            let child_text_color = app
                .parents
                .iter()
                .find_map(|(&child, &parent)| {
                    (parent == btn_id)
                        .then(|| app.text_colors.get(&child).copied())
                        .flatten()
                })
                .ok_or("missing primary button text node")?;
            assert_eq!(child_text_color, Color::from(expected_ink));
            Ok::<_, String>(())
        })();
        DARK_SHOWCASE.with(|flag| flag.set(false));
        result?;
    }
    Ok(())
}

#[component]
fn AccountOverviewProbe() -> impl IntoElement {
    let _focus = KeyboardFocus::install();
    let avatar = signal(None::<nsh_core::element::ImageSrc>);
    let dot = signal(StatusTone::Neutral);
    let clicks = signal(0_u32);
    view()
        .w_full()
        .gap_3()
        .child(circular_avatar(32.0, move || avatar.get(), "测试头像").test_id("probe-avatar"))
        .child(reactive_status_dot(DotSize::Small, move || dot.get()).test_id("probe-dot"))
        .child(profile_stat_row(
            crate::icons::USER,
            "冒险等阶",
            || "60".into(),
            "probe-stat-value",
        ))
        .child(metric_card(
            "摩拉",
            || "700万".into(),
            "probe-mora-value",
            || ("-169万 较上一份".into(), MetricDeltaTone::Negative),
            "probe-mora-delta",
            "probe-mora-card",
        ))
        .child(metric_card_button(
            "祈愿记录",
            move || format!("{}", clicks.get()),
            "probe-wish-value",
            || ("+12 较上一份".into(), MetricDeltaTone::Positive),
            "probe-wish-delta",
            "probe-wish-card",
            move || clicks.update(|count| *count += 1),
        ))
        .child(
            button("切换状态", move || {
                dot.set(StatusTone::Positive);
                avatar.set(Some(nsh_core::element::ImageSrc::svg_markup(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"></svg>"#,
                )));
            })
            .test_id("probe-toggle-state"),
        )
        .child(when(
            move || avatar.get().is_some(),
            || view().test_id("probe-avatar-loaded"),
        ))
        .child(when(
            move || clicks.get() == 1,
            || view().test_id("probe-clicks-1"),
        ))
        .child(when(
            move || clicks.get() == 2,
            || view().test_id("probe-clicks-2"),
        ))
}

#[test]
fn overview_primitives_render_avatar_reactive_dot_and_clickable_metric_card() -> Result<(), String>
{
    let mut app = UiHarness::open::<AccountOverviewProbe>(1040.0, 720.0);
    app.assert_within_viewport("probe-avatar", 1040.0)?;
    app.assert_within_viewport("probe-mora-card", 1040.0)?;
    app.assert_within_viewport("probe-wish-card", 1040.0)?;
    assert!(!app.ids.contains_key("probe-avatar-loaded"));

    // First Tab enters the focus ring on the first interactive node (`probe-wish-card`), Enter clicks #1.
    app.press_key("tab")?;
    app.press_key("enter")?;
    assert!(app.ids.contains_key("probe-clicks-1"));

    app.press("probe-toggle-state")?;
    assert!(app.ids.contains_key("probe-avatar-loaded"));

    app.press("probe-wish-card")?;
    assert!(app.ids.contains_key("probe-clicks-2"));
    Ok(())
}

#[test]
fn disclosure_section_defaults_collapsed_and_toggles_by_pointer_and_keyboard() -> Result<(), String>
{
    let mut app = UiHarness::open::<PokaYokeProbe>(1040.0, 720.0);
    assert!(!app.ids.contains_key("poka-disclosure-content"));
    assert!(!app.ids.contains_key("poka-disclosure-inner"));
    let toggle_id = *app
        .ids
        .get("poka-disclosure-toggle")
        .ok_or("missing disclosure toggle")?;
    assert_eq!(
        app.accessibility_states
            .get(&toggle_id)
            .and_then(|state| state.expanded),
        Some(false)
    );

    app.press("poka-disclosure-toggle")?;
    assert!(app.ids.contains_key("poka-disclosure-content"));
    assert!(app.ids.contains_key("poka-disclosure-inner"));
    assert_eq!(
        app.accessibility_states
            .get(&toggle_id)
            .and_then(|state| state.expanded),
        Some(true)
    );

    app.press("poka-disclosure-toggle")?;
    assert!(!app.ids.contains_key("poka-disclosure-content"));
    assert!(!app.ids.contains_key("poka-disclosure-inner"));

    // Keyboard Tab to disclosure toggle and activate with Enter.
    for _ in 0..32 {
        app.press_key("tab")?;
        if let Ok(()) = app.press_key("enter")
            && app.ids.contains_key("poka-disclosure-content")
        {
            break;
        }
    }
    assert!(app.ids.contains_key("poka-disclosure-content"));
    app.press_key("space")?;
    assert!(!app.ids.contains_key("poka-disclosure-content"));
    Ok(())
}
