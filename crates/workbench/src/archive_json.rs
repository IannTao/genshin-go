//! Native JSON file-picker helper shared by import bridges.

use nsh_core::element::file_dialog;
use nsh_core::file_dialog::FileFilter;
use std::path::PathBuf;

/// Opens the system JSON file picker and awaits the first chosen path.
pub(crate) async fn pick_json_path(format: &'static str) -> Result<Option<PathBuf>, String> {
    file_dialog()
        .title(format!("选择 {format} JSON 文件"))
        .filter(FileFilter::new(format!("{format} JSON"), ["json"]))
        .open_file()
        .await
}
