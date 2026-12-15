//! Safe modal and inline dialog shells shared by archive import flows.

use crate::components::{card_surface, focusable_button};
use crate::keyboard::{FocusHandle, restore_focus, with_modal_scope};
use crate::spacing::{RADIUS_CONTROL, SPACE_2, SPACE_3, SPACE_4, SPACE_6};
use crate::tokens::{BORDER, CARD, DIALOG_BACKDROP};
use crate::typography::card_heading;
use nsh_core::element::{AnyElement, KeyOptions, on_key_with};
use nsh_core::keymap::When;
use nsh_core::prelude::*;
use std::rc::Rc;

/// Props for a safe modal dialog shell.
#[derive(Clone)]
pub struct ModalDialogProps {
    /// Test identifier attached to the native dialog root.
    pub dialog_test_id: &'static str,
    /// Test identifier attached to the dialog card.
    pub card_test_id: &'static str,
    /// Dialog heading and accessible label.
    pub title: SharedString,
    /// Test identifier attached to the safe cancel button.
    pub cancel_test_id: &'static str,
    /// Label of the safe cancel button.
    pub cancel_label: SharedString,
    /// Maximum width of the centered card.
    pub max_width: f32,
    /// Focus handle restored when the dialog closes.
    pub restore_to: Option<FocusHandle>,
}

/// Props for an inline dialog panel shell.
#[derive(Clone)]
pub struct PanelDialogProps {
    /// Test identifier attached to the panel card.
    pub test_id: &'static str,
    /// Panel heading.
    pub title: SharedString,
    /// Test identifier attached to the safe cancel button.
    pub cancel_test_id: &'static str,
    /// Label of the safe cancel button.
    pub cancel_label: SharedString,
}

/// Body and trailing actions of a dialog shell.
///
/// Content is built inside the modal scope so every interactive element lands
/// in the trapped focus layer instead of the page behind the dialog.
pub struct DialogContent {
    /// Dialog body, below the heading and above the action row.
    pub body: AnyElement,
    /// Dialog actions placed after the safe cancel button.
    pub actions: Vec<View>,
}

impl DialogContent {
    /// Creates dialog content from a body and trailing actions.
    #[must_use]
    pub fn new(body: impl IntoElement, actions: impl IntoIterator<Item = View>) -> Self {
        Self {
            body: body.into_element(),
            actions: actions.into_iter().collect(),
        }
    }
}

/// Builds a modal dialog with a trapped tab scope, safe `Esc` cancel,
/// a default focus on the cancel button, and focus restoration on close.
///
/// `content` runs inside the modal scope, so buttons it builds join the
/// dialog's focus layer and the page behind it stays unreachable.
#[must_use]
pub fn modal_dialog(
    props: ModalDialogProps,
    on_cancel: impl Fn() + 'static,
    content: impl FnOnce() -> DialogContent,
) -> Dialog {
    let cancel: Rc<dyn Fn()> = Rc::new(on_cancel);
    let escape_cancel = cancel.clone();
    let modal_cancel = cancel.clone();
    let title = props.title;
    with_modal_scope(props.restore_to, move || {
        register_escape(When::Always, escape_cancel);
        let (cancel_button, cancel_handle) =
            cancel_button(props.cancel_test_id, &props.cancel_label, cancel.clone());
        restore_focus(cancel_handle);
        let content = content();
        nsh_base::dialog()
            .test_id(props.dialog_test_id)
            .role(AccessibilityRole::AlertDialog)
            .label(title.clone())
            .close_on_escape(true)
            .close_on_backdrop_press(false)
            .on_cancel(move || modal_cancel())
            .flex_1()
            .w_full()
            .h_full()
            .bg(DIALOG_BACKDROP.opacity(0.45))
            .items_center()
            .justify_center()
            .p(px(SPACE_4))
            .child(dialog_card(
                props.card_test_id,
                title,
                props.max_width,
                content.body,
                dialog_actions(cancel_button, content.actions),
            ))
    })
}

/// Builds an inline dialog panel with the same title, body, actions, and
/// safe `Esc` cancel semantics as [`modal_dialog`], without taking over focus.
///
/// Use this for import surfaces that expand inside a page instead of opening
/// as a modal; `Esc` cancels only while no text field is editing.
#[must_use]
pub fn panel_dialog(
    props: PanelDialogProps,
    on_cancel: impl Fn() + 'static,
    content: impl FnOnce() -> DialogContent,
) -> View {
    let cancel: Rc<dyn Fn()> = Rc::new(on_cancel);
    register_escape(When::NotEditing, cancel.clone());
    let (cancel_button, _) = cancel_button(props.cancel_test_id, &props.cancel_label, cancel);
    let content = content();
    card_surface()
        .test_id(props.test_id)
        .gap(px(SPACE_3))
        .child(card_heading(props.title))
        .child(body_view(content.body))
        .child(dialog_actions(cancel_button, content.actions))
}

fn cancel_button(
    test_id: &'static str,
    label: &SharedString,
    cancel: Rc<dyn Fn()>,
) -> (View, Option<FocusHandle>) {
    let (button, handle) = focusable_button(label.to_string(), move |_| cancel());
    (button.test_id(test_id), handle)
}

fn register_escape(when: When, cancel: Rc<dyn Fn()>) {
    on_key_with(
        "escape",
        KeyOptions {
            when,
            ..KeyOptions::default()
        },
        move |_| cancel(),
    );
}

fn dialog_card(
    test_id: &'static str,
    title: SharedString,
    max_width: f32,
    body: impl IntoElement,
    actions: View,
) -> View {
    view()
        .test_id(test_id)
        .w_full()
        .min_w(px(0.0))
        .max_w(px(max_width))
        .max_h(relative(1.0))
        .p(px(SPACE_6))
        .gap(px(SPACE_3))
        .rounded(px(RADIUS_CONTROL))
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
        .flex_col()
        .child(card_heading(title))
        .child(body_view(body))
        .child(actions)
}

fn body_view(body: impl IntoElement) -> View {
    view()
        .w_full()
        .min_w(px(0.0))
        .flex_1()
        .min_h(px(0.0))
        .child(body)
}

fn dialog_actions(cancel: View, actions: impl IntoIterator<Item = View>) -> View {
    view()
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_end()
        .gap(px(SPACE_2))
        .child(cancel)
        .children(actions)
}
