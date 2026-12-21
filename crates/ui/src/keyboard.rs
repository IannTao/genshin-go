//! Keyboard focus ring, tab-order traversal, and modal focus-trap management.

use crate::tokens::FOCUS_RING;
use nsh_core::{
    element::{Input, OrderWatch, Owner, create_root, on_key_with, watch_order},
    keymap::When,
    prelude::*,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

/// Opaque handle referencing one registered focusable stop.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct FocusHandle {
    id: u64,
}

#[derive(Clone)]
struct FocusScope(Rc<dyn Fn() -> bool>);

/// Opaque identifier of one roving focus group (a segmented control).
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct FocusGroup(u64);

/// Allocates a roving focus group whose Left / Right arrows move between its
/// registered stops, or `None` when no focus manager is installed.
#[must_use]
pub fn create_focus_group() -> Option<FocusGroup> {
    use_context::<KeyboardFocus>().map(|focus| {
        let id = focus.0.next_group.get();
        focus.0.next_group.set(id + 1);
        FocusGroup(id)
    })
}

enum StopKind {
    Button(Rc<dyn Fn()>),
    Input,
}

struct FocusStop {
    id: u64,
    element: ElementRef,
    visible: Rc<dyn Fn() -> bool>,
    modal_layer: Option<u64>,
    group: Option<u64>,
    kind: StopKind,
}

#[derive(Clone, Copy)]
struct ModalLayer(u64);

#[derive(Clone, Copy)]
struct FocusTarget {
    id: u64,
    element: ElementRef,
    is_input: bool,
}

impl FocusStop {
    fn target(&self) -> FocusTarget {
        FocusTarget {
            id: self.id,
            element: self.element,
            is_input: matches!(self.kind, StopKind::Input),
        }
    }
}

struct FocusInner {
    stops: Rc<RefCell<Vec<FocusStop>>>,
    next_id: Cell<u64>,
    focused: Signal<Option<u64>>,
    keyboard_visible: Signal<bool>,
    order: OrderWatch,
    modal_stack: RefCell<Vec<u64>>,
    next_modal: Cell<u64>,
    next_group: Cell<u64>,
    active: Cell<bool>,
    bindings_owner: RefCell<Option<Owner>>,
}

/// Shared keyboard focus manager installed at the application root.
#[derive(Clone)]
pub struct KeyboardFocus(Rc<FocusInner>);

impl KeyboardFocus {
    /// Installs the global `Tab`, `Shift+Tab`, `Enter`, `Space`, and arrow focus handlers in context.
    #[must_use]
    pub fn install() -> Self {
        let stops = Rc::new(RefCell::new(Vec::<FocusStop>::new()));
        let focused = signal(None::<u64>);
        let keyboard_visible = signal(false);
        let order = {
            let listed = stops.clone();
            let sorted = stops.clone();
            watch_order(
                move || listed.borrow().iter().map(|stop| stop.element).collect(),
                move |indices| {
                    let mut stops = sorted.borrow_mut();
                    let mut taken: Vec<Option<FocusStop>> = stops.drain(..).map(Some).collect();
                    for &index in indices {
                        if let Some(stop) = taken.get_mut(index).and_then(Option::take) {
                            stops.push(stop);
                        }
                    }
                    stops.extend(taken.into_iter().flatten());
                },
            )
        };
        let manager = Self(Rc::new(FocusInner {
            stops,
            next_id: Cell::new(1),
            focused,
            keyboard_visible,
            order,
            modal_stack: RefCell::new(Vec::new()),
            next_modal: Cell::new(1),
            next_group: Cell::new(1),
            active: Cell::new(true),
            bindings_owner: RefCell::new(None),
        }));
        provide_context(manager.clone());
        manager.install_bindings();
        let weak = Rc::downgrade(&manager.0);
        cleanup(move || {
            if let Some(inner) = weak.upgrade()
                && let Some(owner) = inner.bindings_owner.borrow_mut().take()
            {
                owner.dispose();
            }
        });
        manager
    }

    /// Installs the global traversal and activation bindings in their own
    /// owner, so [`Self::set_active`] can remove them entirely from TSX pages.
    fn install_bindings(&self) {
        if self.0.bindings_owner.borrow().is_some() {
            return;
        }
        let forward = self.clone();
        let backward = self.clone();
        let enter = self.clone();
        let space = self.clone();
        let left = self.clone();
        let right = self.clone();
        let (owner, ()) = create_root(move || {
            on_key_with(
                "tab",
                KeyOptions {
                    when: When::Always,
                    repeat: true,
                    ..KeyOptions::default()
                },
                move |_| {
                    if forward.0.active.get() {
                        forward.step(false);
                    }
                },
            );
            on_key_with(
                "shift+tab",
                KeyOptions {
                    when: When::Always,
                    repeat: true,
                    ..KeyOptions::default()
                },
                move |_| {
                    if backward.0.active.get() {
                        backward.step(true);
                    }
                },
            );
            on_key_with(
                "enter",
                KeyOptions {
                    when: When::NotEditing,
                    for_focus: true,
                    ..KeyOptions::default()
                },
                move |_| {
                    if enter.0.active.get() {
                        enter.activate();
                    }
                },
            );
            on_key_with(
                "space",
                KeyOptions {
                    when: When::NotEditing,
                    for_focus: true,
                    ..KeyOptions::default()
                },
                move |_| {
                    if space.0.active.get() {
                        space.activate();
                    }
                },
            );
            on_key_with(
                "left",
                KeyOptions {
                    when: When::NotEditing,
                    for_focus: true,
                    repeat: true,
                    ..KeyOptions::default()
                },
                move |_| {
                    if left.0.active.get() {
                        left.step_group(true);
                    }
                },
            );
            on_key_with(
                "right",
                KeyOptions {
                    when: When::NotEditing,
                    for_focus: true,
                    repeat: true,
                    ..KeyOptions::default()
                },
                move |_| {
                    if right.0.active.get() {
                        right.step_group(false);
                    }
                },
            );
        });
        *self.0.bindings_owner.borrow_mut() = Some(owner);
    }

    fn remove_bindings(&self) {
        if let Some(owner) = self.0.bindings_owner.borrow_mut().take() {
            owner.dispose();
        }
    }

    /// Lets the keys go through to the surface in front while this manager's
    /// Rust views are hidden, and takes them again when they show.
    pub fn set_active(&self, active: bool) {
        self.0.active.set(active);
        if active {
            self.install_bindings();
        } else {
            self.remove_bindings();
        }
    }

    fn register(
        &self,
        element: ElementRef,
        extra_visible: Option<Rc<dyn Fn() -> bool>>,
        group: Option<FocusGroup>,
        kind: StopKind,
    ) -> FocusHandle {
        let scope = use_context::<FocusScope>();
        let modal_layer = use_context::<ModalLayer>().map(|layer| layer.0);
        let group = group.map(|group| group.0);
        let visible: Rc<dyn Fn() -> bool> = match (scope, extra_visible) {
            (Some(scope), Some(extra)) => Rc::new(move || (scope.0)() && extra()),
            (Some(scope), None) => scope.0,
            (None, Some(extra)) => extra,
            (None, None) => Rc::new(|| true),
        };
        let id = self.0.next_id.get();
        self.0.next_id.set(id + 1);
        self.0.stops.borrow_mut().push(FocusStop {
            id,
            element,
            visible,
            modal_layer,
            group,
            kind,
        });
        self.0.order.invalidate();
        let inner = self.0.clone();
        cleanup(move || {
            inner.stops.borrow_mut().retain(|stop| stop.id != id);
            if inner.focused.try_get() == Some(Some(id)) {
                inner.focused.try_set(None);
            }
            inner.order.invalidate();
        });
        FocusHandle { id }
    }

    fn is_ring_shown(&self, handle: FocusHandle) -> bool {
        self.0.keyboard_visible.get() && self.0.focused.get() == Some(handle.id)
    }

    fn previous_input(&self, next_id: u64) -> Option<ElementRef> {
        let current = self.0.focused.get_untracked()?;
        (current != next_id).then(|| {
            self.0
                .stops
                .borrow()
                .iter()
                .find(|stop| stop.id == current && matches!(stop.kind, StopKind::Input))
                .map(|stop| stop.element)
        })?
    }

    fn apply_focus(&self, target: FocusTarget, show_ring: bool, move_platform_focus: bool) {
        let prev_input = self.previous_input(target.id);
        self.0.focused.set(Some(target.id));
        self.0.keyboard_visible.set(show_ring);
        if let Some(prev) = prev_input {
            prev.blur();
        }
        if move_platform_focus {
            if target.is_input {
                target.element.focus();
            } else {
                target.element.set_accessibility_focus();
            }
        }
    }

    fn mark_pointer_focus(&self, handle: FocusHandle) {
        let target = self
            .0
            .stops
            .borrow()
            .iter()
            .find(|stop| stop.id == handle.id)
            .map(FocusStop::target);
        if let Some(target) = target {
            self.apply_focus(target, false, false);
        }
    }

    fn mark_input_focused(&self, handle: FocusHandle) {
        self.0.focused.set(Some(handle.id));
    }

    fn mark_input_blurred(&self, handle: FocusHandle) {
        if self.0.focused.get_untracked() == Some(handle.id) {
            self.0.focused.set(None);
        }
    }

    fn is_active_stop(&self, stop: &FocusStop) -> bool {
        stop.modal_layer == self.0.modal_stack.borrow().last().copied() && (stop.visible)()
    }

    fn step(&self, backward: bool) {
        let current = self.0.focused.get_untracked();
        let target = {
            let stops = self.0.stops.borrow();
            let active: Vec<FocusTarget> = stops
                .iter()
                .filter(|stop| self.is_active_stop(stop))
                .map(FocusStop::target)
                .collect();
            if active.is_empty() {
                return;
            }
            let current_pos = current.and_then(|id| active.iter().position(|item| item.id == id));
            let next_pos = match (current_pos, backward) {
                (Some(pos), false) => (pos + 1) % active.len(),
                (Some(pos), true) => (pos + active.len() - 1) % active.len(),
                (None, false) => 0,
                (None, true) => active.len() - 1,
            };
            active[next_pos]
        };
        self.apply_focus(target, true, true);
    }

    fn step_group(&self, backward: bool) {
        let Some(current) = self.0.focused.get_untracked() else {
            return;
        };
        let target = {
            let stops = self.0.stops.borrow();
            let Some(group) = stops
                .iter()
                .find(|stop| stop.id == current)
                .and_then(|stop| stop.group)
            else {
                return;
            };
            let active: Vec<FocusTarget> = stops
                .iter()
                .filter(|stop| stop.group == Some(group) && self.is_active_stop(stop))
                .map(FocusStop::target)
                .collect();
            if active.is_empty() {
                return;
            }
            let Some(current_pos) = active.iter().position(|item| item.id == current) else {
                return;
            };
            let next_pos = if backward {
                (current_pos + active.len() - 1) % active.len()
            } else {
                (current_pos + 1) % active.len()
            };
            active[next_pos]
        };
        self.apply_focus(target, true, true);
    }

    fn activate(&self) {
        let current = self.0.focused.get_untracked();
        let action = current.and_then(|id| {
            self.0.stops.borrow().iter().find_map(|stop| {
                if stop.id == id
                    && self.is_active_stop(stop)
                    && let StopKind::Button(action) = &stop.kind
                {
                    Some(action.clone())
                } else {
                    None
                }
            })
        });
        if let Some(action) = action {
            self.0.keyboard_visible.set(true);
            action();
        }
    }

    fn focus_handle(&self, handle: FocusHandle) {
        if self.0.focused.try_get().is_none() {
            return;
        }
        let target = self
            .0
            .stops
            .borrow()
            .iter()
            .find(|stop| stop.id == handle.id && self.is_active_stop(stop))
            .map(FocusStop::target);
        if let Some(target) = target {
            self.apply_focus(target, true, true);
        }
    }
}

/// Traps keyboard tab focus inside a modal layer and restores focus to `restore_to` on cleanup.
pub fn with_modal_scope<R>(restore_to: Option<FocusHandle>, render: impl FnOnce() -> R) -> R {
    let Some(focus) = use_context::<KeyboardFocus>() else {
        return render();
    };
    let modal_id = focus.0.next_modal.get();
    focus.0.next_modal.set(modal_id + 1);
    focus.0.modal_stack.borrow_mut().push(modal_id);
    let (owner, result) = create_root(move || {
        provide_context(ModalLayer(modal_id));
        provide_context(FocusScope(Rc::new(|| true)));
        render()
    });
    cleanup(move || {
        owner.dispose();
        focus
            .0
            .modal_stack
            .borrow_mut()
            .retain(|id| *id != modal_id);
        if let Some(handle) = restore_to {
            focus.focus_handle(handle);
        }
    });
    result
}

/// Scopes nested focus stops to the provided `visible` predicate.
pub fn with_scope<R>(visible: impl Fn() -> bool + 'static, render: impl FnOnce() -> R) -> R {
    let parent = use_context::<FocusScope>();
    let combined: Rc<dyn Fn() -> bool> = match parent {
        Some(parent) => Rc::new(move || (parent.0)() && visible()),
        None => Rc::new(visible),
    };
    let (owner, result) = create_root(move || {
        provide_context(FocusScope(combined));
        render()
    });
    cleanup(move || owner.dispose());
    result
}

/// Registers a clickable `View` and passes its [`FocusHandle`] into the press callback.
pub fn register_button_with_handle(
    button: View,
    action: impl Fn(Option<FocusHandle>) + 'static,
    enabled: Option<Rc<dyn Fn() -> bool>>,
) -> (View, Option<FocusHandle>) {
    let slot = Rc::new(Cell::new(None));
    let callback_slot = slot.clone();
    let wrapped: Rc<dyn Fn()> = Rc::new(move || action(callback_slot.get()));
    let (view, handle) = register_button(button, wrapped, enabled);
    slot.set(handle);
    (view, handle)
}

/// Registers a clickable `View` in the active keyboard focus ring and press handler.
pub fn register_button(
    button: View,
    action: Rc<dyn Fn()>,
    enabled: Option<Rc<dyn Fn() -> bool>>,
) -> (View, Option<FocusHandle>) {
    register_button_in_group(button, action, enabled, None)
}

/// Registers a clickable `View` in the active keyboard focus ring and press
/// handler, as a stop of `group` when given.
pub fn register_button_in_group(
    button: View,
    action: Rc<dyn Fn()>,
    enabled: Option<Rc<dyn Fn() -> bool>>,
    group: Option<FocusGroup>,
) -> (View, Option<FocusHandle>) {
    let Some(focus) = use_context::<KeyboardFocus>() else {
        let disabled_enabled = enabled.clone();
        return (
            button
                .disabled(move || disabled_enabled.as_ref().is_some_and(|enabled| !enabled()))
                .on_press(move || {
                    if enabled.as_ref().is_none_or(|enabled| enabled()) {
                        action();
                    }
                }),
            None,
        );
    };
    let element = element_ref();
    let press_enabled = enabled.clone();
    let disabled_enabled = enabled.clone();
    let handle = focus.register(element, enabled, group, StopKind::Button(action.clone()));
    let ring_focus = focus.clone();
    let press_focus = focus;
    let view = button
        .element_ref(&element)
        .on_press(move || {
            if press_enabled.as_ref().is_some_and(|enabled| !enabled()) {
                return;
            }
            press_focus.mark_pointer_focus(handle);
            action();
        })
        .disabled(move || disabled_enabled.as_ref().is_some_and(|enabled| !enabled()))
        .style_when(
            move || ring_focus.is_ring_shown(handle),
            |style| {
                style
                    .ring(px(2.0))
                    .ring_color(FOCUS_RING)
                    .ring_offset(px(1.0))
            },
        );
    (view, Some(handle))
}

/// Registers an [`Input`] field in the keyboard tab-traversal list.
#[must_use]
pub fn register_input(field: Input) -> Input {
    let Some(focus) = use_context::<KeyboardFocus>() else {
        return field;
    };
    let element = element_ref();
    let handle = focus.register(element, None, None, StopKind::Input);
    let on_focus = focus.clone();
    let on_blur = focus;
    field
        .element_ref(&element)
        .on_focus(move || on_focus.mark_input_focused(handle))
        .on_blur(move || on_blur.mark_input_blurred(handle))
        .focus_visible(|style| {
            style
                .ring(px(2.0))
                .ring_color(FOCUS_RING)
                .ring_offset(px(1.0))
        })
}

/// Moves keyboard focus to `handle` when a focus manager is active in context.
pub fn restore_focus(handle: Option<FocusHandle>) {
    if let (Some(focus), Some(handle)) = (use_context::<KeyboardFocus>(), handle) {
        focus.focus_handle(handle);
    }
}

/// Returns the active [`KeyboardFocus`] manager from context, if installed.
#[must_use]
pub fn current_focus() -> Option<KeyboardFocus> {
    use_context::<KeyboardFocus>()
}

/// Restores keyboard focus to `handle` using a previously captured [`KeyboardFocus`].
pub fn restore_focus_with(focus: Option<&KeyboardFocus>, handle: Option<FocusHandle>) {
    if let (Some(focus), Some(handle)) = (focus, handle) {
        focus.focus_handle(handle);
    }
}
