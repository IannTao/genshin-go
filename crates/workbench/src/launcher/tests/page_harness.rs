//! Lightweight single-page UI harness and shared test fixtures.
//!
//! Unlike the full-shell [`super::tests::harness::LayoutHarness`], `PageHarness`
//! mounts one supplied view without a global static `Mutex` registry: the view
//! builder is handed directly to the thread-local test root, so fixtures such
//! as a fake desktop or proxy stay ordinary `Rc` values owned by the test.

use super::{
    DesktopHost, ElevatedRestartError, ElevationStatus, LoginItemRead, LoginItemState,
    LoginItemWrite, MiyoushePort, Page, PlaytimeSample, StartupElevationBlock,
};
use crate::{
    community_sign_in::{
        Operation as CommunityOperation, Reward, SignInRequest as CommunitySignInRequest,
        SignInResult,
    },
    game_sign_in::{GameSignInResult, Operation as GameOperation},
    local_db::AppDataDir,
    sign_in::{Clock, Completion},
};
use genshin_go_ui::components::{hairline, vertical_hairline};
use genshin_go_ui::spacing::{NARROW_CONTENT_WIDTH, SPACE_7};
use genshin_go_ui::tokens::{INK, PAPER};
use nsh_core::{
    ApproxTextEngine, Bounds, Color, Core, EventKind, EventPayload, MountBatch, MountItem, NodeId,
    PayloadValue, Points, ROOT_ID, ViewKind,
    element::Root,
    keymap::{KeyMatch, Keymap, Keystroke},
    prelude::*,
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, AtomicU64, Ordering},
    },
    time::{Duration, UNIX_EPOCH},
};

pub(crate) const SAMPLE_WALL: u64 = 1_800_000_000;
pub(crate) const SAMPLE_DAY: u64 = SAMPLE_WALL / 86_400;
const TEST_PNG_BASE64: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAAC0lEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

/// One valid 1×1 PNG for deterministic cached-image UI assertions.
pub(crate) fn test_png() -> Result<Vec<u8>, String> {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    STANDARD
        .decode(TEST_PNG_BASE64)
        .map_err(|error| error.to_string())
}

const SHARED_TEST_IDS: &[&str] = &["launcher-page-title", "launcher-page-shell"];

thread_local! {
    static MOUNTED_PAGE: RefCell<Option<Box<dyn FnOnce() -> View>>> =
        const { RefCell::new(None) };
}

#[derive(Clone, PartialEq, Props)]
struct PageRootProps {
    token: Prop<u64>,
}

#[component]
fn PageRoot(props: PageRootProps) -> impl IntoElement {
    let _ = props.token.get_untracked();
    let build = MOUNTED_PAGE.with(|slot| slot.borrow_mut().take());
    build.map_or_else(view, |build| build())
}

static NEXT_PAGE_ROOT: AtomicU64 = AtomicU64::new(1);

/// Inspection and interaction driver for one mounted view tree.
pub(crate) struct PageHarness {
    pub(crate) core: Core<ApproxTextEngine>,
    node_test_ids: HashMap<NodeId, String>,
    pub(crate) ids: HashMap<String, NodeId>,
    frames: HashMap<NodeId, Bounds<Points>>,
    parents: HashMap<NodeId, NodeId>,
    pub(crate) attached: HashSet<NodeId>,
    hidden: HashSet<NodeId>,
    horizontal_scrolls: HashSet<NodeId>,
    texts: HashMap<NodeId, String>,
    labels: HashMap<NodeId, String>,
    backgrounds: HashMap<NodeId, u32>,
    kinds: HashMap<NodeId, ViewKind>,
    roles: HashMap<NodeId, AccessibilityRole>,
    disabled_nodes: HashSet<NodeId>,
    opacities: HashMap<NodeId, f32>,
    text_spans: HashMap<NodeId, Vec<TextSpanStyle>>,
    keymap: Option<Arc<Keymap>>,
}

type TextSpanStyle = (Color, f32, u16);
type TextNodeSpans = (String, Vec<TextSpanStyle>);

impl PageHarness {
    /// Mounts `build()` as the root view at `width x height` without any
    /// global lookup table: the closure is moved into a thread-local slot for
    /// the test root component and runs inside its reactive owner.
    pub(crate) fn open(width: f32, height: f32, build: impl FnOnce() -> View + 'static) -> Self {
        let mut core = Core::new(ApproxTextEngine, size(px(width), px(height)));
        core.set_content_culling(false);
        MOUNTED_PAGE.with(|slot| *slot.borrow_mut() = Some(Box::new(build)));
        let token = NEXT_PAGE_ROOT.fetch_add(1, Ordering::Relaxed);
        core.mount_root(&Root::new::<PageRoot>(move || PageRootProps {
            token: Prop::new(token),
        }));
        let mut harness = Self {
            core,
            node_test_ids: HashMap::new(),
            ids: HashMap::new(),
            frames: HashMap::new(),
            parents: HashMap::new(),
            attached: HashSet::new(),
            hidden: HashSet::new(),
            horizontal_scrolls: HashSet::new(),
            texts: HashMap::new(),
            labels: HashMap::new(),
            backgrounds: HashMap::new(),
            kinds: HashMap::new(),
            roles: HashMap::new(),
            disabled_nodes: HashSet::new(),
            opacities: HashMap::new(),
            text_spans: HashMap::new(),
            keymap: None,
        };
        harness.sync();
        harness
    }

    pub(crate) fn run_tasks(&mut self) {
        for _ in 0..8 {
            self.core.run_component_tasks();
            self.sync();
        }
    }

    pub(crate) fn quit(&mut self) {
        let _ = self.core.start_quit();
        self.sync();
    }

    pub(crate) fn sync(&mut self) {
        while let Some(batch) = self.core.commit() {
            self.record(batch);
        }
    }

    fn record(&mut self, batch: MountBatch) {
        for item in batch.items {
            match item {
                MountItem::Create { id, kind } => {
                    self.kinds.insert(id, kind);
                }
                MountItem::ViewProps { id, props } => {
                    if let Some(test_id) = props.test_id {
                        self.node_test_ids.insert(id, test_id.to_string());
                    } else {
                        self.node_test_ids.remove(&id);
                    }
                    if let Some(label) = props.accessibility.label {
                        self.labels.insert(id, label.to_string());
                    }
                    self.roles.insert(id, props.accessibility.role);
                    if props.accessibility.state.disabled {
                        self.disabled_nodes.insert(id);
                    } else {
                        self.disabled_nodes.remove(&id);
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
                    self.backgrounds.insert(id, style.background_color.0);
                    self.opacities.insert(id, style.opacity);
                }
                MountItem::ScrollConfig { id, horizontal, .. } => {
                    if horizontal {
                        self.horizontal_scrolls.insert(id);
                    } else {
                        self.horizontal_scrolls.remove(&id);
                    }
                }
                MountItem::Text { id, text, .. } => {
                    self.texts.insert(id, text.text.clone());
                    self.text_spans.insert(
                        id,
                        text.spans
                            .iter()
                            .map(|span| {
                                (
                                    span.style.color,
                                    span.style.font_size.0,
                                    span.style.font_weight,
                                )
                            })
                            .collect(),
                    );
                }
                MountItem::Delete { id } => {
                    self.frames.remove(&id);
                    self.parents.remove(&id);
                    self.attached.remove(&id);
                    self.hidden.remove(&id);
                    self.horizontal_scrolls.remove(&id);
                    self.node_test_ids.remove(&id);
                    self.texts.remove(&id);
                    self.labels.remove(&id);
                    self.backgrounds.remove(&id);
                    self.kinds.remove(&id);
                    self.roles.remove(&id);
                    self.disabled_nodes.remove(&id);
                    self.opacities.remove(&id);
                    self.text_spans.remove(&id);
                }
                MountItem::Keymap(keymap) => {
                    self.keymap = Some(keymap);
                }
                _ => {}
            }
        }
        self.ids.clear();
        for (&id, test_id) in &self.node_test_ids {
            if !self.attached.contains(&id) || !self.is_visible(id) {
                continue;
            }
            if let Some(previous) = self.ids.insert(test_id.clone(), id)
                && previous != id
                && !SHARED_TEST_IDS.contains(&test_id.as_str())
            {
                panic!("duplicate mounted test_id {test_id:?} on nodes {previous:?} and {id:?}");
            }
        }
    }

    pub(crate) fn press(&mut self, test_id: &str) {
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

    pub(crate) fn press_key(&mut self, key: &str) -> Result<(), String> {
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

    pub(crate) fn type_text(&mut self, test_id: &str, text: &str) {
        let Some(&id) = self.ids.get(test_id) else {
            panic!("missing node for test_id {test_id}");
        };
        assert!(
            self.core.component_event(
                id,
                EventKind::ChangeText,
                &EventPayload::Text {
                    text: text.to_owned(),
                    count: 1,
                },
            ),
            "node {test_id} did not handle text input"
        );
        self.sync();
    }

    pub(crate) fn set_viewport(&mut self, width: f32, height: f32) {
        self.core.set_viewport(size(px(width), px(height)));
        self.sync();
    }

    pub(crate) fn frame(&self, test_id: &str) -> Bounds<Points> {
        let Some(&id) = self.ids.get(test_id) else {
            panic!("missing node for test_id {test_id}");
        };
        let Some(&frame) = self.frames.get(&id) else {
            panic!("missing frame for test_id {test_id}");
        };
        frame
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

    pub(crate) fn absolute_frame(&self, test_id: &str) -> Bounds<Points> {
        let Some(&id) = self.ids.get(test_id) else {
            panic!("missing node for test_id {test_id}");
        };
        let Some(mut frame) = self.frames.get(&id).copied() else {
            panic!("missing frame for test_id {test_id}");
        };
        let mut current = id;
        while let Some(parent) = self.parents.get(&current).copied() {
            if let Some(parent_frame) = self.frames.get(&parent) {
                frame.origin.x += parent_frame.origin.x;
                frame.origin.y += parent_frame.origin.y;
            }
            current = parent;
        }
        frame
    }

    pub(crate) fn has(&self, test_id: &str) -> bool {
        self.ids.contains_key(test_id)
    }

    pub(crate) fn kind(&self, test_id: &str) -> Option<ViewKind> {
        self.ids
            .get(test_id)
            .and_then(|id| self.kinds.get(id).copied())
    }

    /// Visible nodes whose test id starts with `prefix`.
    pub(crate) fn mounted(&self, prefix: &str) -> usize {
        self.ids.keys().filter(|id| id.starts_with(prefix)).count()
    }

    pub(crate) fn label(&self, test_id: &str) -> String {
        let Some(&id) = self.ids.get(test_id) else {
            panic!("missing node for test_id {test_id}");
        };
        self.labels.get(&id).cloned().unwrap_or_default()
    }

    pub(crate) fn text(&self, test_id: &str) -> String {
        let Some(&id) = self.ids.get(test_id) else {
            panic!("missing node for test_id {test_id}");
        };
        self.texts.get(&id).cloned().unwrap_or_else(|| {
            let mut text = String::new();
            self.descendant_text(id, &mut text);
            text
        })
    }

    /// Collects the text of a wrapper node's descendants when the test ID names a view.
    fn descendant_text(&self, id: NodeId, text: &mut String) {
        for (&child, &parent) in &self.parents {
            if parent != id {
                continue;
            }
            if let Some(value) = self.texts.get(&child) {
                text.push_str(value);
            }
            self.descendant_text(child, text);
        }
    }

    pub(crate) fn absolute_frames_with_prefix(
        &self,
        prefix: &str,
    ) -> Vec<(String, Bounds<Points>)> {
        let mut frames = self
            .node_test_ids
            .iter()
            .filter(|(_, test_id)| test_id.starts_with(prefix))
            .filter(|&(&id, test_id)| self.ids.get(test_id).is_some_and(|&visible| visible == id))
            .map(|(&_, test_id)| (test_id.clone(), self.absolute_frame(test_id)))
            .collect::<Vec<_>>();
        frames.sort_by(|(first_id, first), (second_id, second)| {
            first
                .origin
                .y
                .0
                .total_cmp(&second.origin.y.0)
                .then_with(|| first.origin.x.0.total_cmp(&second.origin.x.0))
                .then_with(|| first_id.cmp(second_id))
        });
        frames
    }

    /// Whether `id` sits inside a horizontally scrollable viewport, where
    /// content is allowed to be wider than the window.
    fn inside_horizontal_scroll(&self, mut id: NodeId) -> bool {
        while let Some(&parent) = self.parents.get(&id) {
            if self.horizontal_scrolls.contains(&parent) {
                return true;
            }
            id = parent;
        }
        false
    }

    pub(crate) fn assert_prefix_within_viewport(&self, prefix: &str, viewport_width: f32) {
        let frames = self.absolute_frames_with_prefix(prefix);
        assert!(
            !frames.is_empty(),
            "expected at least one visible node with prefix '{prefix}'"
        );
        let mut seen = HashSet::new();
        for (test_id, frame) in &frames {
            assert!(seen.insert(test_id.clone()), "duplicate test_id {test_id}");
            if self
                .ids
                .get(test_id)
                .is_some_and(|&id| self.inside_horizontal_scroll(id))
            {
                continue;
            }
            let right = frame.origin.x.0 + frame.size.width.0;
            assert!(
                frame.origin.x.0 >= -0.5 && right <= viewport_width + 1.0,
                "node {test_id} overflows viewport width {viewport_width}: x={}, right={right}",
                frame.origin.x.0
            );
        }
    }

    pub(crate) fn visible_texts(&self) -> Vec<String> {
        self.texts
            .iter()
            .filter(|&(&id, _)| self.attached.contains(&id) && self.is_visible(id))
            .map(|(_, value)| value.clone())
            .collect()
    }

    pub(crate) fn assert_no_technical_jargon(&self, label: &str) {
        const FORBIDDEN_PLAYER_JARGON: [&str; 12] = [
            "goodKey",
            "内部 ID",
            "SQLite",
            "DPAPI",
            "已缓存图片",
            "按需懒加载",
            "离线占位",
            "GOOD",
            "GUID",
            "普通启动",
            "补签",
            "保底上限",
        ];
        for text in self.visible_texts() {
            for jargon in FORBIDDEN_PLAYER_JARGON {
                assert!(
                    !text.contains(jargon),
                    "{label}: player-facing text leaked technical jargon '{jargon}': {text}"
                );
            }
        }
    }

    /// Visible nodes whose resolved background is the primary action fill.
    ///
    /// `primary_button` and the few direct `PRIMARY_BG` action buttons are the
    /// only places the palette uses this fill, so matching the resolved token
    /// counts primary actions without depending on per-page test-id naming.
    pub(crate) fn primary_action_nodes(&self) -> Vec<String> {
        let fills = [
            Color::from(genshin_go_ui::tokens::PRIMARY_BG.light).0,
            Color::from(genshin_go_ui::tokens::PRIMARY_BG.dark).0,
        ];
        let mut nodes = self
            .backgrounds
            .iter()
            .filter(|(id, color)| fills.contains(color) && self.is_visible(**id))
            .map(|(&id, _)| {
                self.node_test_ids
                    .get(&id)
                    .cloned()
                    .unwrap_or_else(|| format!("node-{id}"))
            })
            .collect::<Vec<_>>();
        nodes.sort();
        nodes
    }

    pub(crate) fn assert_single_primary_action(&self, label: &str) {
        let primaries = self.primary_action_nodes();
        assert!(
            primaries.len() <= 1,
            "{label}: single screen must hold at most one primary action, found {primaries:?}"
        );
    }

    fn node_absolute_frame(&self, id: NodeId) -> Option<Bounds<Points>> {
        let mut frame = *self.frames.get(&id)?;
        let mut current = id;
        while let Some(parent) = self.parents.get(&current).copied() {
            if let Some(parent_frame) = self.frames.get(&parent) {
                frame.origin.x += parent_frame.origin.x;
                frame.origin.y += parent_frame.origin.y;
            }
            current = parent;
        }
        Some(frame)
    }

    fn is_disabled_subtree(&self, mut id: NodeId) -> bool {
        loop {
            if self.disabled_nodes.contains(&id) {
                return true;
            }
            let Some(parent) = self.parents.get(&id).copied() else {
                return false;
            };
            id = parent;
        }
    }

    fn effective_opacity(&self, mut id: NodeId) -> f32 {
        let mut opacity = 1.0_f32;
        loop {
            opacity *= self.opacities.get(&id).copied().unwrap_or(1.0);
            let Some(parent) = self.parents.get(&id).copied() else {
                return opacity;
            };
            id = parent;
        }
    }

    fn inside_test_id(&self, mut id: NodeId, target_test_id: &str) -> bool {
        loop {
            if self
                .node_test_ids
                .get(&id)
                .is_some_and(|test_id| test_id == target_test_id)
            {
                return true;
            }
            let Some(parent) = self.parents.get(&id).copied() else {
                return false;
            };
            id = parent;
        }
    }

    fn descendant_plain_text(&self, id: NodeId, text: &mut String) {
        if let Some(value) = self.texts.get(&id) {
            text.push_str(value);
        }
        self.descendant_text(id, text);
    }

    fn effective_bg(&self, id: NodeId, dark: bool, include_opacity: bool) -> (f32, f32, f32) {
        fn color_to_rgba(color: Color) -> (f32, f32, f32, f32) {
            let (r, g, b, a) = color.to_f64();
            #[expect(
                clippy::cast_possible_truncation,
                reason = "color channels map directly to f32 for WCAG luminance math"
            )]
            (r as f32, g as f32, b as f32, a as f32)
        }
        fn blend_over(dst: (f32, f32, f32), src: (f32, f32, f32, f32)) -> (f32, f32, f32) {
            let a = src.3.clamp(0.0, 1.0);
            (
                dst.0 * (1.0 - a) + src.0 * a,
                dst.1 * (1.0 - a) + src.1 * a,
                dst.2 * (1.0 - a) + src.2 * a,
            )
        }
        let mut chain = Vec::new();
        let mut current = Some(id);
        while let Some(node) = current {
            chain.push(node);
            current = self.parents.get(&node).copied();
        }
        chain.reverse();
        let paper = color_to_rgba(Color::from(if dark { PAPER.dark } else { PAPER.light }));
        let mut bg = (paper.0, paper.1, paper.2);
        for ancestor in chain {
            if let Some(&raw) = self.backgrounds.get(&ancestor) {
                let (r, g, b, a) = color_to_rgba(Color(raw));
                if a > 0.0 {
                    let op = if include_opacity {
                        self.opacities.get(&ancestor).copied().unwrap_or(1.0)
                    } else {
                        1.0
                    };
                    bg = blend_over(bg, (r, g, b, a * op));
                }
            }
        }
        bg
    }

    fn rgb_contrast_ratio(fg: (f32, f32, f32), bg: (f32, f32, f32)) -> f32 {
        fn luminance(rgb: (f32, f32, f32)) -> f32 {
            fn linear(c: f32) -> f32 {
                if c <= 0.040_45 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            }
            0.2126 * linear(rgb.0) + 0.7152 * linear(rgb.1) + 0.0722 * linear(rgb.2)
        }
        let l1 = luminance(fg);
        let l2 = luminance(bg);
        let (lighter, darker) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
        (lighter + 0.05) / (darker + 0.05)
    }

    pub(crate) fn assert_rendered_text_contrast(&self, label: &str, dark: bool) {
        for (&id, kind) in &self.kinds {
            if *kind != ViewKind::Text || !self.attached.contains(&id) || !self.is_visible(id) {
                continue;
            }
            let Some(frame) = self.node_absolute_frame(id) else {
                continue;
            };
            if frame.size.width.0 <= 0.0 || frame.size.height.0 <= 0.0 {
                continue;
            }
            let Some(text_value) = self.texts.get(&id) else {
                continue;
            };
            if text_value.trim().is_empty() {
                continue;
            }
            let opacity = self.effective_opacity(id);
            if opacity <= 0.01 {
                continue;
            }
            let disabled = self.is_disabled_subtree(id);
            let bg = self.effective_bg(id, dark, !disabled);
            let Some(spans) = self.text_spans.get(&id) else {
                continue;
            };
            for &(fg_color, font_size, font_weight) in spans {
                let (fg_r, fg_g, fg_b, fg_a) = fg_color.to_f64();
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "text color alpha maps cleanly to f32 for WCAG blending"
                )]
                let fg_a = (fg_a as f32).clamp(0.0, 1.0);
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "text color channels map cleanly to f32 for WCAG blending"
                )]
                let fg = (
                    bg.0 * (1.0 - fg_a) + (fg_r as f32) * fg_a,
                    bg.1 * (1.0 - fg_a) + (fg_g as f32) * fg_a,
                    bg.2 * (1.0 - fg_a) + (fg_b as f32) * fg_a,
                );
                let ratio = Self::rgb_contrast_ratio(fg, bg);
                let large = font_size >= 18.0 || (font_size >= 14.0 && font_weight >= 700);
                let min_ratio = if disabled || opacity < 0.99 {
                    2.5
                } else if large {
                    3.0
                } else {
                    4.5
                };
                assert!(
                    ratio >= min_ratio,
                    "{label}: text contrast {ratio:.2}:1 < {min_ratio:.1}:1 for {:?} (test_id={:?}, bg={bg:?}, fg={fg:?}, disabled={disabled})",
                    text_value,
                    self.node_test_ids.get(&id)
                );
            }
        }
    }

    fn is_non_compact_button_id(test_id: &str) -> bool {
        test_id.starts_with("nav-")
            || test_id.contains("-toggle")
            || test_id.contains("-card")
            || test_id.starts_with("achievement-collection-")
            || test_id.starts_with("achievement-row-")
            || test_id.starts_with("encyclopedia-card-")
            || test_id.starts_with("encyclopedia-result-")
            || test_id.starts_with("encyclopedia-search-expand-")
            || test_id.starts_with("roster-card-")
            || test_id.starts_with("plugin-card-")
            || test_id.starts_with("home-preset-")
            || test_id.starts_with("candidate-")
            || test_id.starts_with("account-candidate-")
            || test_id.starts_with("growth-plan-")
    }

    pub(crate) fn assert_no_stretched_buttons(&self, label: &str, viewport_width: f32) {
        if viewport_width < 1000.0 {
            return;
        }
        for (&id, &role) in &self.roles {
            if role != AccessibilityRole::Button
                || !self.attached.contains(&id)
                || !self.is_visible(id)
                || self.inside_test_id(id, "launcher-sidebar")
            {
                continue;
            }
            let test_id = self.node_test_ids.get(&id).map_or("", String::as_str);
            if Self::is_non_compact_button_id(test_id) && test_id != "achievement-batch-toggle" {
                continue;
            }
            let Some(frame) = self.node_absolute_frame(id) else {
                continue;
            };
            let mut text = String::new();
            self.descendant_plain_text(id, &mut text);
            let trimmed = text.trim();
            if trimmed.is_empty() || trimmed.chars().count() > 16 {
                continue;
            }
            assert!(
                frame.size.width.0 < 360.0,
                "{label}: compact button stretched to {}px (test_id={test_id:?}, text={trimmed:?})",
                frame.size.width.0
            );
        }
    }

    pub(crate) fn assert_bounded_inputs(&self, label: &str) {
        for (&id, &kind) in &self.kinds {
            if kind != ViewKind::Input || !self.attached.contains(&id) || !self.is_visible(id) {
                continue;
            }
            let Some(frame) = self.node_absolute_frame(id) else {
                continue;
            };
            let test_id = self.node_test_ids.get(&id).map_or("", String::as_str);
            let max_allowed = if test_id.ends_with("-search") {
                360.0
            } else {
                560.0
            };
            assert!(
                frame.size.width.0 <= max_allowed + 1.0,
                "{label}: input width {}px exceeds {max_allowed}px limit (test_id={test_id:?})",
                frame.size.width.0
            );
        }
    }

    pub(crate) fn assert_no_long_eyebrow_copy(&self, label: &str) {
        for (&id, &kind) in &self.kinds {
            if kind != ViewKind::Text || !self.attached.contains(&id) || !self.is_visible(id) {
                continue;
            }
            let Some(spans) = self.text_spans.get(&id) else {
                continue;
            };
            let is_eyebrow = spans.iter().any(|&(_, size, _)| size <= 11.5);
            if !is_eyebrow {
                continue;
            }
            let Some(text) = self.texts.get(&id) else {
                continue;
            };
            let len = text.trim().chars().count();
            assert!(
                len <= 32,
                "{label}: eyebrow text ({len} chars > 32) used for paragraph copy (test_id={:?}, text={text:?})",
                self.node_test_ids.get(&id)
            );
        }
    }

    fn expected_page_max_width(nav_test_id: &str) -> f32 {
        match nav_test_id {
            "nav-settings" => genshin_go_ui::spacing::CONTENT_NARROW_MAX_WIDTH,
            "nav-account" | "nav-wishes" | "nav-inventory" | "nav-achievements"
            | "nav-encyclopedia" => genshin_go_ui::spacing::CONTENT_WIDE_MAX_WIDTH,
            _ => genshin_go_ui::spacing::CONTENT_MAX_WIDTH,
        }
    }

    pub(crate) fn visible_text_spans_matching_prefix(
        &self,
        prefix: &str,
        exclude_subprefix: &str,
    ) -> Result<(String, Vec<TextNodeSpans>), String> {
        let (&row_id, row_test_id) = self
            .node_test_ids
            .iter()
            .find(|&(&id, test_id)| {
                test_id
                    .strip_prefix(prefix)
                    .is_some_and(|rest| !rest.starts_with(exclude_subprefix))
                    && self.attached.contains(&id)
                    && self.is_visible(id)
            })
            .ok_or_else(|| format!("missing mounted node matching {prefix}"))?;

        let mut stack = vec![row_id];
        let mut text_nodes = Vec::new();
        while let Some(node) = stack.pop() {
            for (&child, &parent) in &self.parents {
                if parent == node && self.attached.contains(&child) && self.is_visible(child) {
                    if self.kinds.get(&child) == Some(&ViewKind::Text)
                        && let Some(spans) = self.text_spans.get(&child)
                    {
                        let label = self.texts.get(&child).cloned().unwrap_or_default();
                        text_nodes.push((label, spans.clone()));
                    }
                    stack.push(child);
                }
            }
        }
        Ok((row_test_id.clone(), text_nodes))
    }

    /// Puts the topbar in the requested theme and requires the toggle to
    /// report it, so a dropped press fails where it happened.
    pub(crate) fn set_dark(&mut self, dark: bool) {
        if (self.label("launcher-theme-toggle") == "切换浅色模式") != dark {
            self.press("launcher-theme-toggle");
        }
        assert_eq!(
            self.label("launcher-theme-toggle") == "切换浅色模式",
            dark,
            "theme toggle did not reach dark={dark}"
        );
    }

    /// Puts the topbar in the requested sidebar state and requires the
    /// toggle's label (and its `expanded` accessibility state) to report it.
    pub(crate) fn set_sidebar_collapsed(&mut self, collapsed: bool) {
        if (self.label("launcher-sidebar-toggle") == "展开侧栏") != collapsed {
            self.press("launcher-sidebar-toggle");
        }
        assert_eq!(
            self.label("launcher-sidebar-toggle") == "展开侧栏",
            collapsed,
            "sidebar toggle did not reach collapsed={collapsed}"
        );
    }

    /// Checks the structural sidebar contract instead of one pixel width:
    /// the toggle reports the state, the content starts at the sidebar's
    /// right edge and fills the window, and collapsing strictly narrows the
    /// sidebar while widening content. `expanded` carries the width pair seen
    /// in the expanded state of the current viewport.
    pub(crate) fn assert_sidebar_contract(
        &self,
        label: &str,
        viewport_width: f32,
        collapsed: bool,
        expanded: &mut Option<(f32, f32)>,
    ) {
        self.assert_sidebar_fills_viewport(label, viewport_width);
        let sidebar = self.absolute_frame("launcher-sidebar");
        let content = self.absolute_frame("launcher-content");
        if collapsed {
            let (expanded_sidebar, expanded_content) = expanded.unwrap_or_else(|| {
                panic!("{label}: the expanded state must be measured before the collapsed one")
            });
            assert!(
                sidebar.size.width.0 < expanded_sidebar,
                "{label}: collapsing must narrow the sidebar: {} vs {expanded_sidebar}",
                sidebar.size.width.0
            );
            assert!(
                content.size.width.0 > expanded_content,
                "{label}: collapsing must widen content: {} vs {expanded_content}",
                content.size.width.0
            );
        } else {
            *expanded = Some((sidebar.size.width.0, content.size.width.0));
        }
    }

    /// Checks that the sidebar is a navigation column that the content
    /// follows with no gap or overlap, and that both fill the window width.
    pub(crate) fn assert_sidebar_fills_viewport(&self, label: &str, viewport_width: f32) {
        assert_eq!(self.label("launcher-sidebar"), "主导航");
        let sidebar = self.absolute_frame("launcher-sidebar");
        let content = self.absolute_frame("launcher-content");
        assert!(
            sidebar.size.width.0 > 0.0 && sidebar.size.height.0 > 0.0,
            "{label}: empty sidebar {sidebar:?}"
        );
        assert!(
            content.size.width.0 > 0.0 && content.size.height.0 > 0.0,
            "{label}: empty content {content:?}"
        );
        assert!(
            content.origin.x.0 >= sidebar.size.width.0
                && content.origin.x.0 - sidebar.size.width.0 <= 1.0,
            "{label}: content must follow the sidebar's right edge (a 1px separator at most): \
             sidebar={sidebar:?}, content={content:?}"
        );
        assert!(
            (content.origin.x.0 + content.size.width.0 - viewport_width).abs() <= 0.5,
            "{label}: sidebar and content must fill {viewport_width}px: sidebar={sidebar:?}, content={content:?}"
        );
    }

    pub(crate) fn assert_page_ui_contract(
        &mut self,
        nav_test_id: &str,
        expected_title: &str,
        content_prefix: &str,
        data_state: PageDataState,
    ) {
        self.press(nav_test_id);
        let title = self.text("launcher-page-title");
        assert!(
            title.contains(expected_title),
            "{nav_test_id}: expected title '{expected_title}', got '{title}'"
        );

        // Normalize to the default appearance before walking the matrix.
        self.set_dark(false);
        self.set_sidebar_collapsed(false);

        for (width, height) in [(1920.0, 1080.0), (1040.0, 720.0), (760.0, 600.0)] {
            self.set_viewport(width, height);
            let mut expanded = None;
            for dark in [false, true] {
                self.set_dark(dark);
                for collapsed in [false, true] {
                    self.set_sidebar_collapsed(collapsed);
                    let label = format!(
                        "{nav_test_id} {width}x{height} dark={dark} collapsed={collapsed} {data_state:?}"
                    );
                    self.assert_sidebar_contract(&label, width, collapsed, &mut expanded);
                    self.assert_prefix_within_viewport(content_prefix, width);
                    self.assert_prefix_within_viewport("launcher-", width);
                    let max_width = Self::expected_page_max_width(nav_test_id);
                    assert!(
                        self.has("launcher-page-shell"),
                        "{label}: missing launcher-page-shell"
                    );
                    let content = self.absolute_frame("launcher-content");
                    let shell = self.absolute_frame("launcher-page-shell");
                    assert!(
                        shell.size.width.0 <= max_width + 1.0,
                        "{label}: launcher-page-shell width {} > max_width {max_width}",
                        shell.size.width.0
                    );
                    let left_margin = shell.origin.x.0 - content.origin.x.0;
                    let right_margin = (content.origin.x.0 + content.size.width.0)
                        - (shell.origin.x.0 + shell.size.width.0);
                    assert!(
                        (left_margin - right_margin).abs() <= 2.0,
                        "{label}: launcher-page-shell not centered (left={left_margin}, right={right_margin})"
                    );
                    // The logical content width decides the breakpoint: narrow
                    // content keeps 12px page padding, wide content 28px. This
                    // catches a stale window() width that leaves 760x600 wide.
                    let title = self.absolute_frame("launcher-page-title");
                    let padding = title.origin.x.0 - shell.origin.x.0;
                    let expected_padding = if content.size.width.0 < NARROW_CONTENT_WIDTH {
                        12.0
                    } else {
                        SPACE_7
                    };
                    assert!(
                        (padding - expected_padding).abs() <= 1.0,
                        "{label}: launcher-page-shell padding {padding} != {expected_padding} for content width {} (shell={shell:?}, title={title:?})",
                        content.size.width.0
                    );
                    self.assert_no_technical_jargon(&label);
                    self.assert_single_primary_action(&label);
                    self.assert_rendered_text_contrast(&label, dark);
                    self.assert_no_stretched_buttons(&label, width);
                    self.assert_bounded_inputs(&label);
                    self.assert_no_long_eyebrow_copy(&label);
                }
            }
        }

        if data_state == PageDataState::Empty {
            // Issue #183: the tightest supported content width is 280px; with
            // the icon-only sidebar that is a 353px viewport. The matrix ends
            // dark + collapsed, so this keeps the original tightest state.
            self.set_viewport(353.0, 600.0);
            assert_eq!(
                self.label("launcher-sidebar-toggle"),
                "展开侧栏",
                "{nav_test_id}: the tightest viewport must stay icon-only"
            );
            self.assert_sidebar_fills_viewport(nav_test_id, 353.0);
            self.assert_prefix_within_viewport(content_prefix, 353.0);
            self.assert_prefix_within_viewport("launcher-", 353.0);
            self.assert_no_technical_jargon(&format!("{nav_test_id} tight narrow"));
        }

        self.set_dark(false);
        self.set_sidebar_collapsed(false);
        self.set_viewport(1040.0, 720.0);
    }
}

/// Seed state a page contract is evaluated against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PageDataState {
    /// No UID, no authorization, no imported records.
    Empty,
    /// One active UID with authorization, roster, inventory, wishes, and achievements.
    Filled,
}

/// Shared test shell chrome with exactly one page mounted.
pub(super) fn shell_layout(
    appearance: super::PreferencesController,
    page: Signal<Page>,
    has_desktop: bool,
    content: impl IntoElement,
) -> View {
    view()
        .w_full()
        .h_full()
        .flex_col()
        .bg(PAPER)
        .text_color(INK)
        .child(super::topbar::topbar(appearance))
        .child(hairline())
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .flex_row()
                .child(super::sidebar::sidebar(
                    page,
                    appearance,
                    has_desktop,
                    None,
                    &super::sidebar::AccountSidebarState::unauthenticated(),
                ))
                .child(vertical_hairline())
                .child(
                    view()
                        .test_id("launcher-content")
                        .flex_1()
                        .min_w(px(0.0))
                        .child(content),
                ),
        )
}

/// Opens the shared shell chrome with one page mounted and a memory-or-file
/// settings runtime, without mounting the other nine workbench pages.
pub(crate) fn open_single_page_shell(
    width: f32,
    height: f32,
    target: Page,
    root: PathBuf,
    persist_settings: bool,
    has_desktop: bool,
    build: impl FnOnce(Signal<Page>) -> View + 'static,
) -> PageHarness {
    PageHarness::open(width, height, move || {
        let _keyboard = genshin_go_ui::keyboard::KeyboardFocus::install();
        let app_data = AppDataDir::new(&root).map_err(|error| error.clone());
        let settings = match &app_data {
            Ok(directory) if persist_settings => {
                crate::settings::Settings::open(&directory.settings_path())
            }
            _ => crate::settings::Settings::memory(),
        };
        let runtime = super::settings::SettingsRuntime::new(&settings, &app_data, None);
        let appearance = runtime.preferences();
        let page = signal(target);
        let panel = super::sidebar::panel(page, target, appearance, move || build(page));
        shell_layout(appearance, page, has_desktop, panel)
    })
}

/// Temporary data directory removed when the guard drops.
pub(crate) struct TempDirGuard(pub(crate) PathBuf);

impl TempDirGuard {
    pub(crate) fn new(prefix: &str) -> Result<Self, String> {
        static TEST_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);
        let seq = TEST_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "genshin-go-{prefix}-{}-{}-{seq}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        std::fs::create_dir_all(&root).map_err(|error| error.to_string())?;
        Ok(Self(root))
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Seed for the fake desktop's elevation state.
#[derive(Clone, Debug)]
pub(crate) struct TestElevation {
    pub(crate) status: ElevationStatus,
    pub(crate) outcome: Result<(), ElevatedRestartError>,
    pub(crate) block: Option<StartupElevationBlock>,
}

impl Default for TestElevation {
    fn default() -> Self {
        Self {
            status: ElevationStatus::Unsupported,
            outcome: Err(ElevatedRestartError::Unsupported),
            block: None,
        }
    }
}

/// Reusable fake [`DesktopHost`] with no global registry.
pub(crate) struct TestDesktopHost {
    discovered: Vec<PathBuf>,
    running: bool,
    login_state: Mutex<LoginItemState>,
    login_calls: Mutex<Vec<bool>>,
    elevation_status: Mutex<ElevationStatus>,
    elevation_outcome: Mutex<Result<(), ElevatedRestartError>>,
    startup_block: Mutex<Option<StartupElevationBlock>>,
    restarts: AtomicU32,
}

impl TestDesktopHost {
    pub(crate) fn new(discovered: Vec<PathBuf>, running: bool) -> Self {
        Self {
            discovered,
            running,
            login_state: Mutex::new(LoginItemState::Disabled),
            login_calls: Mutex::new(Vec::new()),
            elevation_status: Mutex::new(ElevationStatus::Unsupported),
            elevation_outcome: Mutex::new(Err(ElevatedRestartError::Unsupported)),
            startup_block: Mutex::new(None),
            restarts: AtomicU32::new(0),
        }
    }

    pub(crate) fn with_login(self, state: LoginItemState) -> Self {
        *self
            .login_state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = state;
        self
    }

    pub(crate) fn with_elevation(self, elevation: TestElevation) -> Self {
        *self
            .elevation_status
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = elevation.status;
        *self
            .elevation_outcome
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = elevation.outcome;
        *self
            .startup_block
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = elevation.block;
        self
    }

    pub(crate) fn login_item_state(&self) -> LoginItemState {
        *self
            .login_state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(crate) fn set_login_item_state(&self, state: LoginItemState) {
        *self
            .login_state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = state;
    }

    pub(crate) fn login_item_calls(&self) -> Vec<bool> {
        self.login_calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    pub(crate) fn elevation_restarts(&self) -> u32 {
        self.restarts.load(Ordering::SeqCst)
    }

    pub(crate) fn set_elevation_outcome(&self, outcome: Result<(), ElevatedRestartError>) {
        *self
            .elevation_outcome
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = outcome;
    }
}

impl DesktopHost for TestDesktopHost {
    fn discover(&self) -> Result<Vec<PathBuf>, String> {
        Ok(self.discovered.clone())
    }

    fn validate(&self, directory: &Path) -> Result<PathBuf, String> {
        Ok(directory.to_path_buf())
    }

    fn playtime_sample(&self) -> Result<PlaytimeSample, String> {
        Ok(PlaytimeSample {
            running: self.running,
            wall_clock: UNIX_EPOCH + Duration::from_secs(SAMPLE_WALL),
            active: Duration::from_secs(SAMPLE_WALL),
        })
    }

    fn login_item(&self) -> LoginItemRead {
        let state = self.login_item_state();
        Box::pin(async move { state })
    }

    fn set_login_item(&self, enabled: bool) -> LoginItemWrite {
        self.login_calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(enabled);
        let state = self.login_item_state();
        if state == LoginItemState::Unavailable {
            return Box::pin(async { Err("当前环境不支持开机自启".to_owned()) });
        }
        let next = if enabled {
            LoginItemState::Enabled
        } else {
            LoginItemState::Disabled
        };
        self.set_login_item_state(next);
        Box::pin(async move { Ok(next) })
    }

    fn elevation_status(&self) -> ElevationStatus {
        *self
            .elevation_status
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn restart_elevated(&self) -> Result<(), ElevatedRestartError> {
        self.restarts.fetch_add(1, Ordering::SeqCst);
        self.elevation_outcome
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn startup_elevation_block(&self) -> Option<StartupElevationBlock> {
        *self
            .startup_block
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// Deterministic [`MiyoushePort`] used by UI fixtures.
#[derive(Clone, Copy)]
pub(crate) struct TestMiyoushe {
    pub(crate) day: u64,
}

impl TestMiyoushe {
    pub(crate) const fn new(day: u64) -> Self {
        Self { day }
    }
}

impl MiyoushePort for TestMiyoushe {
    fn sign_in_clock(&self) -> Option<Clock> {
        Some(Clock {
            day: self.day,
            suspended: Duration::ZERO,
        })
    }

    fn community_sign_in(&self, _request: CommunitySignInRequest) -> CommunityOperation {
        Box::pin(async {
            Ok(SignInResult {
                completion: Completion::AlreadySigned,
                reward_claimed: true,
                reward: Some(Reward {
                    name: "原石".into(),
                    count: 30,
                }),
            })
        })
    }

    fn game_sign_in(&self, _request: crate::game_sign_in::GameSignInRequest) -> GameOperation {
        Box::pin(async {
            Ok(GameSignInResult {
                completion: Completion::AlreadySigned,
                reward_name: Some("原石".into()),
                reward_count: Some(20),
                month_signed_days: Some(12),
            })
        })
    }

    fn sync_mihoyo_materials(
        &self,
        _request: crate::launcher::MaterialSyncRequest,
    ) -> crate::launcher::MaterialSyncOperation {
        Box::pin(async {
            Ok(std::collections::BTreeMap::from([
                ("Mora".to_owned(), 500),
                ("Wolfhook".to_owned(), 42),
            ]))
        })
    }

    fn verify_role(
        &self,
        _authorization: crate::accounts::Authorization,
        _device_id: String,
    ) -> crate::accounts::AccountOperation<crate::accounts::VerifiedRoleInfo> {
        Box::pin(async move {
            Ok(crate::accounts::VerifiedRoleInfo {
                uid: "123450541".into(),
                nickname: Some("望月旅人".into()),
                region_name: Some("天空岛".into()),
                adventure_rank: Some(60),
            })
        })
    }

    fn fetch_account_profile(
        &self,
        request: genshin_go_core::miyoushe::game_record::GameRecordRequest,
    ) -> genshin_go_core::miyoushe::game_record::GameRecordOperation {
        Box::pin(async move {
            Ok(genshin_go_core::model::AccountProfileCache {
                uid: request.account.uid,
                nickname: Some("望月旅人".into()),
                region_name: Some("天空岛".into()),
                avatar_url: None,
                adventure_rank: Some(60),
                active_days: Some(820),
                achievement_number: Some(1280),
                avatar_number: Some(68),
                full_fetter_avatar_num: Some(26),
                spiral_abyss: Some("12-3".into()),
                role_combat_round: Some(10),
                updated_at: 1_700_000_000,
            })
        })
    }
}

pub(crate) fn assert_within_width(inner: Bounds<Points>, outer: Bounds<Points>, label: &str) {
    assert!(
        inner.size.width.0 > 0.0 && inner.size.width.0 <= outer.size.width.0 + 1.0,
        "{label}: {inner:?} is wider than {outer:?}"
    );
}

pub(crate) fn assert_horizontally_inside(
    inner: Bounds<Points>,
    outer: Bounds<Points>,
    label: &str,
) {
    assert!(
        inner.size.width.0 > 0.0
            && inner.size.height.0 > 0.0
            && inner.origin.x.0 >= outer.origin.x.0 - 1.0
            && inner.origin.x.0 + inner.size.width.0 <= outer.origin.x.0 + outer.size.width.0 + 1.0,
        "{label}: {inner:?} is horizontally outside {outer:?}"
    );
}

pub(crate) fn assert_inside(inner: Bounds<Points>, outer: Bounds<Points>, label: &str) {
    assert!(
        inner.size.width.0 > 0.0
            && inner.size.height.0 > 0.0
            && inner.origin.x.0 >= outer.origin.x.0 - 1.0
            && inner.origin.y.0 >= outer.origin.y.0 - 1.0
            && inner.origin.x.0 + inner.size.width.0 <= outer.origin.x.0 + outer.size.width.0 + 1.0
            && inner.origin.y.0 + inner.size.height.0
                <= outer.origin.y.0 + outer.size.height.0 + 1.0,
        "{label}: {inner:?} is outside {outer:?}"
    );
}
