//! Native host component that initializes the shared workbench bridge runtime.

use crate::launcher::WorkbenchRuntime;
use nsh_core::prelude::*;

/// Events the native bridge host emits to the TSX application root.
#[derive(Debug, Clone, PartialEq, Event)]
pub enum BridgeHostEvent {
    /// The workbench services and native bridges are installed.
    Ready,
}

/// Installs the shared Rust services and bridges and reports when the TSX shell may mount.
///
/// The shell gates page mounting on Ready so every page's initial
/// subscription reads an installed runtime snapshot.
#[component]
pub fn BridgeHost(cx: Scope<BridgeHostEvent>) -> impl IntoElement {
    #[cfg(target_os = "windows")]
    if crate::instance::refuse_unusable_development_launch() {
        eprintln!(
            "开发构建必须通过 ./scripts/dev-launch.ps1 启动，或显式设置绝对路径的 GENSHIN_GO_DATA_DIR；拒绝使用默认用户数据目录。"
        );
        std::process::exit(2);
    }
    crate::launcher::install_bridge_runtime(WorkbenchRuntime::native());
    effect(move || cx.emit(BridgeHostEvent::Ready));
    view()
}
