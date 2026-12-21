//! Rust workbench pages embedded in the TSX application shell.

use super::{BuiltWorkbench, Page, build_workbench, settings};
use genshin_go_core::settings::ThemePreference;
use genshin_go_ui::components::StatusTone;
use nsh_core::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Props connecting the TSX shell with the embedded Rust workbench pages.
#[derive(Debug, Clone, PartialEq, Props)]
pub struct WorkbenchProps {
    /// Currently selected page key owned by the TSX shell (`home`, `game`, ...).
    pub page: Prop<SharedString>,
    /// Theme preference to persist: `system`, `light` or `dark`.
    pub theme: Prop<SharedString>,
    /// Increases whenever the TSX shell asks to apply [`Self::theme`]; `0` skips it.
    pub theme_request: Prop<u32>,
    /// Whether the sidebar is shown in its icon-only collapsed form.
    pub sidebar_collapsed: Prop<bool>,
    /// Increases whenever the TSX shell asks to apply [`Self::sidebar_collapsed`]; `0` skips it.
    pub sidebar_request: Prop<u32>,
}

/// Events the embedded Rust workbench reports back to the TSX shell.
#[derive(Debug, Clone, PartialEq, Event)]
pub enum WorkbenchEvent {
    /// The embedded workbench switched to another page.
    #[args(page)]
    Page(SharedString),
    /// The persisted theme preference changed (for example from Settings).
    #[args(theme)]
    Theme(SharedString),
    /// The persisted sidebar collapsed state changed.
    #[args(collapsed)]
    Sidebar(bool),
    /// The sidebar account summary changed.
    #[args(title, subtitle, tone, status_title, status_subtitle)]
    Account(
        SharedString,
        SharedString,
        SharedString,
        SharedString,
        SharedString,
    ),
    /// A Rust page asked to open one entity detail in the TSX encyclopedia.
    #[args(category, slug, name)]
    EncyclopediaOpen(SharedString, SharedString, SharedString),
}

/// Embedded Rust workbench pages rendered inside the TSX application shell.
///
/// The TSX shell owns the window title bar, navigation rail, account card,
/// theme controls and notification bar. This component mounts the ten
/// existing Rust pages with their shared session state, scrolling and
/// keyboard focus registration unchanged.
#[component]
pub fn Workbench(props: WorkbenchProps, cx: Scope<WorkbenchEvent>) -> impl IntoElement {
    #[cfg(target_os = "windows")]
    if crate::instance::refuse_unusable_development_launch() {
        eprintln!(
            "开发构建必须通过 ./scripts/dev-launch.ps1 启动，或显式设置绝对路径的 GENSHIN_GO_DATA_DIR；拒绝使用默认用户数据目录。"
        );
        std::process::exit(2);
    }
    let keyboard = genshin_go_ui::keyboard::KeyboardFocus::install();
    let external_library_open: Rc<dyn Fn(crate::encyclopedia::EntryRef)> = Rc::new(move |entry| {
        if let Some((category, slug, name)) = crate::encyclopedia::bridge::entry_identity(entry) {
            cx.emit(WorkbenchEvent::EncyclopediaOpen(
                category.into(),
                slug.into(),
                name.into(),
            ));
        }
    });
    #[cfg(feature = "fixture")]
    let runtime = super::embedded_runtime();
    #[cfg(not(feature = "fixture"))]
    let runtime = super::WorkbenchRuntime::native();
    let BuiltWorkbench {
        page,
        appearance,
        account_sidebar,
        content,
        settings_bridge,
        account_bridge,
        home_game_bridge,
        #[cfg(target_os = "windows")]
        wishes_bridge,
        plugins_bridge,
        #[cfg(target_os = "windows")]
        profile_bridge,
        ..
    } = build_workbench(
        runtime,
        super::BuildOptions {
            external_encyclopedia_open: Some(external_library_open),
            include_settings_page: false,
            include_account_page: false,
            include_home_game_pages: false,
            include_wishes_page: false,
            include_plugins_page: false,
            embed_data_pages: false,
            include_profile_page: false,
        },
    );
    if let Some(bridge) = settings_bridge {
        bridge.install();
        settings::mount_notifications();
    }
    if let Some(bridge) = account_bridge {
        bridge.install();
        crate::accounts::mount_notifications();
    }
    if let Some(bridge) = home_game_bridge {
        bridge.install();
        super::home_game_bridge::mount_notifications();
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(bridge) = wishes_bridge {
            bridge.install();
            crate::wishes::bridge::mount_notifications();
        }
        if let Some(bridge) = plugins_bridge {
            bridge.install();
        }
        crate::plugins::mount_notifications();
        if let Some(bridge) = profile_bridge {
            bridge.install();
            bridge.prime_cache();
            crate::profile_bridge::mount_notifications();
        }
    }

    // Keep the Rust keyboard manager's global keys out of TSX-owned pages:
    // while the embedded workbench is hidden, Tab/Enter/Space/arrows must
    // reach the TSX surface and its dialogs.
    effect(move || {
        let requested = props.page.get();
        keyboard.set_active(
            requested != "settings"
                && requested != "encyclopedia"
                && requested != "account"
                && requested != "home"
                && requested != "game"
                && requested != "wishes"
                && requested != "plugins"
                && requested != "inventory"
                && requested != "achievements"
                && requested != "profile",
        );
    });

    // TSX page selection drives the embedded page signal.
    effect(move || {
        let requested = props.page.get();
        let Some(target) = Page::from_key(&requested) else {
            return;
        };
        if page.get_untracked() != target {
            page.set(target);
        }
    });

    // Internal page links update the TSX shell navigation.
    let reported_page = Rc::new(Cell::new(page.get_untracked()));
    effect(move || {
        let current = page.get();
        if reported_page.get() != current {
            reported_page.set(current);
            cx.emit(WorkbenchEvent::Page(current.key().into()));
        }
    });

    // Persisted appearance choices (including Settings changes) update the TSX shell.
    let theme_initialized = Rc::new(Cell::new(false));
    let last_theme = Rc::new(Cell::new(ThemePreference::System));
    let collapsed_initialized = Rc::new(Cell::new(false));
    let last_collapsed = Rc::new(Cell::new(false));
    effect(move || {
        let theme = appearance.theme_preference();
        if !theme_initialized.get() || last_theme.get() != theme {
            theme_initialized.set(true);
            last_theme.set(theme);
            cx.emit(WorkbenchEvent::Theme(theme_key(theme).into()));
        }
        let collapsed = appearance.is_collapsed();
        if !collapsed_initialized.get() || last_collapsed.get() != collapsed {
            collapsed_initialized.set(true);
            last_collapsed.set(collapsed);
            cx.emit(WorkbenchEvent::Sidebar(collapsed));
        }
    });

    // TSX theme and sidebar controls persist into the shared Settings store.
    let last_theme_request = Rc::new(Cell::new(0_u32));
    effect(move || {
        let request = props.theme_request.get();
        if request == 0 || last_theme_request.get() == request {
            return;
        }
        last_theme_request.set(request);
        let theme = parse_theme(&props.theme.get());
        if appearance.theme_preference() != theme {
            appearance.set_theme(theme);
        }
    });
    let last_sidebar_request = Rc::new(Cell::new(0_u32));
    effect(move || {
        let request = props.sidebar_request.get();
        if request == 0 || last_sidebar_request.get() == request {
            return;
        }
        last_sidebar_request.set(request);
        let collapsed = props.sidebar_collapsed.get();
        if appearance.is_collapsed() != collapsed {
            genshin_go_ui::motion::animate_layout_once();
            appearance.set_sidebar_collapsed(collapsed);
        }
    });

    // The account card in the TSX sidebar mirrors the Rust account summary.
    let account_last = Rc::new(RefCell::new(None::<AccountSnapshot>));
    effect(move || {
        let snapshot = AccountSnapshot {
            title: (account_sidebar.title)(),
            subtitle: (account_sidebar.subtitle)(),
            tone: status_tone_key((account_sidebar.status_tone)()),
            status_title: (account_sidebar.status_title)(),
            status_subtitle: (account_sidebar.status_subtitle)(),
        };
        let changed = {
            let last = account_last.borrow();
            last.as_ref() != Some(&snapshot)
        };
        if changed {
            cx.emit(WorkbenchEvent::Account(
                snapshot.title.clone().into(),
                snapshot.subtitle.clone().into(),
                snapshot.tone.into(),
                snapshot.status_title.clone().into(),
                snapshot.status_subtitle.clone().into(),
            ));
            *account_last.borrow_mut() = Some(snapshot);
        }
    });

    content
}

#[derive(PartialEq, Eq)]
struct AccountSnapshot {
    title: String,
    subtitle: String,
    tone: &'static str,
    status_title: String,
    status_subtitle: String,
}

fn parse_theme(theme: &str) -> ThemePreference {
    match theme {
        "light" => ThemePreference::Light,
        "dark" => ThemePreference::Dark,
        _ => ThemePreference::System,
    }
}

const fn theme_key(theme: ThemePreference) -> &'static str {
    match theme {
        ThemePreference::System => "system",
        ThemePreference::Light => "light",
        ThemePreference::Dark => "dark",
    }
}

const fn status_tone_key(tone: StatusTone) -> &'static str {
    match tone {
        StatusTone::Accent => "accent",
        StatusTone::Warning => "warning",
        StatusTone::Danger => "danger",
        StatusTone::Neutral => "neutral",
        StatusTone::Positive => "positive",
        StatusTone::Negative => "negative",
    }
}
