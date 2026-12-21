//! File picker buttons for JSON archive imports.

use genshin_go_ui::components::button;
use nsh_core::element::pick_paths;
use nsh_core::file_dialog::{FileFilter, OpenDialog};
use nsh_core::prelude::*;
use std::path::PathBuf;
use std::rc::Rc;

pub(crate) fn file_button(
    format: &'static str,
    on_pick: impl Fn(Result<PathBuf, String>) + 'static,
) -> impl IntoElement {
    file_button_labeled(format!("选择 {format} 文件"), format, on_pick)
}

pub(crate) fn file_button_labeled(
    label: impl Into<String>,
    format: &'static str,
    on_pick: impl Fn(Result<PathBuf, String>) + 'static,
) -> View {
    button(label.into(), json_file_action(format, on_pick))
}

/// Opens the system JSON file picker and awaits the first chosen path.
pub(crate) async fn pick_json_path(format: &'static str) -> Result<Option<PathBuf>, String> {
    let request = pick_paths(
        OpenDialog::files()
            .title(format!("选择 {format} JSON 文件"))
            .filter(FileFilter::new(format!("{format} JSON"), ["json"])),
    );
    request
        .await
        .map(|paths| paths.and_then(|paths| paths.into_iter().next()))
}

/// Builds the JSON file-picker action shared by file buttons and guided CTAs.
pub(crate) fn json_file_action(
    format: &'static str,
    on_pick: impl Fn(Result<PathBuf, String>) + 'static,
) -> impl Fn() + 'static {
    let owner = Owner::current();
    let on_pick = Rc::new(on_pick);
    move || {
        let on_pick = on_pick.clone();
        owner.run(move || {
            let request = pick_paths(
                OpenDialog::files()
                    .title(format!("选择 {format} JSON 文件"))
                    .filter(FileFilter::new(format!("{format} JSON"), ["json"])),
            );
            spawn(async move {
                match request.await {
                    Ok(Some(paths)) => {
                        if let Some(path) = paths.into_iter().next() {
                            on_pick(Ok(path));
                        }
                    }
                    Ok(None) => (),
                    Err(error) => on_pick(Err(error)),
                }
            });
        });
    }
}
