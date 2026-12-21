//! Native JSON file-picker helper shared by import bridges.

use nsh_core::element::pick_paths;
use nsh_core::file_dialog::{FileFilter, OpenDialog};
use std::path::PathBuf;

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
