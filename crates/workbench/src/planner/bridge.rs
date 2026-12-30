//! Independent planner domain bridge.
//!
//! Target/scenario/resource actions persist through the planner domain and
//! publish the shared profile snapshot through `ProfileChannel` and
//! `RoleDataRevisions.planner`. The TSX planner panel talks to `NativePlanner`
//! directly; `profile_bridge.rs` no longer owns planner actions.
//!
//! Revision and cache ownership: `docs/architecture/profile-domain.md`.

use super::{
    PlannerUiState, ResourceLongRequest, RunRequest, add_scenario, add_target, apply_action_result,
    begin_resource_long, begin_run, cancel_save, confirm_save, delete_scenario, delete_target,
    empty_snapshot_json, evaluate_blocking, move_target, prepare_resource_long, prepare_run,
    refresh_resource, resource_progress_json, run_blocking, save_preset, save_resource,
    set_target_enabled, store_resource_error, store_resource_long, store_resource_long_error,
    store_run, store_run_error, update_scenario, update_target,
};
use crate::error_text::Notice;
use crate::local_db::LocalDb;
use crate::profile_bridge::{ProfileBridge, current_snapshot, with_bridge};
use artifact_engine::{FarmControl, FarmProgress, ResourceEngine};
use nsh_core::prelude::*;
use serde_json::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

fn planner_context(bridge: &ProfileBridge) -> Result<(String, LocalDb), String> {
    let uid = bridge
        .active_uid()
        .ok_or_else(|| "尚未选择游戏 UID".to_owned())?;
    let db = bridge
        .database()
        .map_err(|_| "本机数据暂不可用".to_owned())?;
    Ok((uid, db))
}

fn with_planner_action(
    bridge: &ProfileBridge,
    clear_result: bool,
    action: impl FnOnce(
        &LocalDb,
        &str,
        Option<&crate::encyclopedia::Data>,
        &mut PlannerUiState,
    ) -> Result<Notice, String>,
) {
    bridge.invalidate_planner_revision();
    let (uid, db) = match planner_context(bridge) {
        Ok(context) => context,
        Err(error) => {
            bridge.with_planner(|state| apply_action_result(state, None, Err(error), false));
            return;
        }
    };
    let data = bridge.encyclopedia_data();
    bridge.with_planner(|state| {
        let result = action(&db, &uid, data.as_deref(), state);
        apply_action_result(state, Some(&uid), result, clear_result);
    });
}

/// Executes one planner action against the shared bridge snapshot seam.
fn run_planner_action(action: impl FnOnce(&ProfileBridge)) -> Value {
    with_bridge(action)
}

/// Independent artifact planner service module.
#[module]
pub struct NativePlanner;

#[module]
#[expect(
    clippy::needless_pass_by_value,
    reason = "native module actions receive request arguments by value from TSX"
)]
impl NativePlanner {
    /// Adds one roster character's default build template as a saved target.
    pub(crate) fn add_target(request: Value, _cx: &mut ModuleCx) -> Value {
        run_planner_action(|bridge| {
            let identity = request
                .get("identity")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            with_planner_action(bridge, true, move |db, uid, data, _| {
                add_target(db, uid, data, &identity)
            });
        })
    }

    /// Validates and saves one edited build target.
    pub(crate) fn update_target(request: Value, _cx: &mut ModuleCx) -> Value {
        run_planner_action(|bridge| {
            with_planner_action(bridge, true, move |db, uid, _, _| {
                update_target(db, uid, &request)
            });
        })
    }

    /// Enables or disables one build target for optimization runs.
    pub(crate) fn set_target_enabled(request: Value, _cx: &mut ModuleCx) -> Value {
        run_planner_action(|bridge| {
            let target_id = request
                .get("targetId")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let enabled = request
                .get("enabled")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            with_planner_action(bridge, true, move |db, uid, _, _| {
                set_target_enabled(db, uid, &target_id, enabled)
            });
        })
    }

    /// Moves one target up or down in priority order.
    pub(crate) fn move_target(request: Value, _cx: &mut ModuleCx) -> Value {
        run_planner_action(|bridge| {
            let target_id = request
                .get("targetId")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let direction = request
                .get("direction")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            with_planner_action(bridge, true, move |db, uid, _, _| {
                move_target(db, uid, &target_id, &direction)
            });
        })
    }

    /// Deletes one test-free build target after UI confirmation.
    pub(crate) fn delete_target(request: Value, _cx: &mut ModuleCx) -> Value {
        run_planner_action(|bridge| {
            let target_id = request
                .get("targetId")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            with_planner_action(bridge, true, move |db, uid, _, _| {
                delete_target(db, uid, &target_id)
            });
        })
    }

    /// Adds one simultaneous-use scenario.
    pub(crate) fn add_scenario(request: Value, _cx: &mut ModuleCx) -> Value {
        run_planner_action(|bridge| {
            with_planner_action(bridge, true, move |db, uid, _, _| {
                add_scenario(db, uid, &request)
            });
        })
    }

    /// Updates one simultaneous-use scenario's name and policy.
    pub(crate) fn update_scenario(request: Value, _cx: &mut ModuleCx) -> Value {
        run_planner_action(|bridge| {
            with_planner_action(bridge, true, move |db, uid, _, _| {
                update_scenario(db, uid, &request)
            });
        })
    }

    /// Deletes one simultaneous-use scenario.
    pub(crate) fn delete_scenario(request: Value, _cx: &mut ModuleCx) -> Value {
        run_planner_action(|bridge| {
            let scenario_id = request
                .get("scenarioId")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            with_planner_action(bridge, true, move |db, uid, _, _| {
                delete_scenario(db, uid, &scenario_id)
            });
        })
    }

    /// Saves one solved build as an offline preset or opens overwrite confirmation.
    pub(crate) fn save_preset(request: Value, _cx: &mut ModuleCx) -> Value {
        run_planner_action(|bridge| {
            with_planner_action(bridge, false, move |db, uid, data, state| {
                save_preset(db, state, uid, data, &request)
            });
            bridge
                .auto_wear_session()
                .notify_preset_automation_changed();
        })
    }

    /// Confirms and writes the pending preset save or overwrite.
    pub(crate) fn save_preset_confirm(_cx: &mut ModuleCx) -> Value {
        run_planner_action(|bridge| {
            with_planner_action(bridge, false, move |db, uid, _, state| {
                confirm_save(db, state, uid)
            });
            bridge
                .auto_wear_session()
                .notify_preset_automation_changed();
        })
    }

    /// Dismisses the pending preset save confirmation.
    pub(crate) fn save_preset_cancel(_cx: &mut ModuleCx) -> Value {
        run_planner_action(|bridge| {
            bridge.invalidate_planner_revision();
            bridge.with_planner(cancel_save);
        })
    }

    /// Requests cooperative cancellation of the running background optimization.
    pub(crate) fn cancel(_cx: &mut ModuleCx) -> Value {
        if let Some(bridge) = ProfileBridge::current() {
            bridge.with_planner(|state| state.request_cancel());
        }
        current_snapshot()
    }

    /// Requests cancellation of the running long-horizon resource comparison.
    pub(crate) fn resource_cancel(_cx: &mut ModuleCx) -> Value {
        if let Some(bridge) = ProfileBridge::current() {
            bridge.with_planner(|state| state.request_resource_cancel());
        }
        current_snapshot()
    }

    /// Reads lightweight progress for the active long-horizon comparison.
    pub(crate) fn resource_progress(_cx: &mut ModuleCx) -> Value {
        let Some(bridge) = ProfileBridge::current() else {
            return json!({ "active": false, "progress": 0.0 });
        };
        bridge.with_planner(|state| resource_progress_json(state))
    }

    /// Recomputes immediate elixir and dust recommendations for one target.
    pub(crate) fn resource_refresh(request: Value, _cx: &mut ModuleCx) -> Value {
        run_planner_action(|bridge| {
            bridge.invalidate_planner_revision();
            let context = planner_context(bridge);
            let (uid, db) = match context {
                Ok(value) => value,
                Err(error) => {
                    if let Some(active_uid) = bridge.active_uid() {
                        bridge
                            .with_planner(|state| store_resource_error(state, &active_uid, error));
                    } else {
                        bridge.with_planner(|state| {
                            apply_action_result(state, None, Err(error), false);
                        });
                    }
                    return;
                }
            };
            bridge.with_planner(|state| {
                let result = refresh_resource(&db, state, &uid, &request);
                if let Err(error) = result {
                    store_resource_error(state, &uid, error);
                }
            });
        })
    }

    /// Saves resource budgets, progress calibration and farming assumptions.
    pub(crate) fn resource_save(request: Value, _cx: &mut ModuleCx) -> Value {
        run_planner_action(|bridge| {
            bridge.invalidate_planner_revision();
            let context = planner_context(bridge);
            let (uid, db) = match context {
                Ok(value) => value,
                Err(error) => {
                    if let Some(active_uid) = bridge.active_uid() {
                        bridge.with_planner(|state| {
                            store_resource_error(state, &active_uid, error.clone());
                        });
                    }
                    bridge.with_planner(|state| {
                        apply_action_result(state, None, Err(error), false);
                    });
                    return;
                }
            };
            bridge.with_planner(|state| {
                let result = save_resource(&db, state, &uid, &request);
                if let Err(error) = &result {
                    store_resource_error(state, &uid, error.clone());
                }
                apply_action_result(state, Some(&uid), result, false);
            });
        })
    }

    /// Runs the multi-demand optimizer and waterfall evaluation off the UI thread.
    pub(crate) async fn run(request: Value) -> Value {
        let Some(bridge) = ProfileBridge::current() else {
            return empty_snapshot_json();
        };
        bridge.invalidate_planner_revision();
        let Some(uid) = bridge.active_uid() else {
            return bridge.snapshot_value();
        };
        let Some(db) = bridge.database().ok() else {
            bridge
                .with_planner(|state| store_run_error(state, &uid, "本机数据暂不可用".to_owned()));
            return bridge.snapshot_value();
        };
        let run_request = match prepare_run(&db, &uid, &request) {
            Ok(request) => request,
            Err(error) => {
                bridge.with_planner(|state| store_run_error(state, &uid, error));
                return bridge.snapshot_value();
            }
        };
        let cancel = Arc::new(AtomicBool::new(false));
        bridge.with_planner(|state| begin_run(state, &uid, Arc::clone(&cancel)));
        let RunRequest {
            uid: run_uid,
            inventory,
            targets,
            scenarios,
            policy,
            objective,
            five_star_artifact_count,
        } = run_request;
        let result = run_blocking(move || {
            evaluate_blocking(&inventory, &targets, &scenarios, policy, objective, &cancel)
        })
        .await;
        bridge.invalidate_planner_revision();
        let current_uid = bridge.active_uid();
        if current_uid.as_deref() != Some(run_uid.as_str()) {
            return bridge.snapshot_value();
        }
        bridge.with_planner(|state| match result {
            Ok(Ok(evaluation)) => {
                store_run(state, &run_uid, five_star_artifact_count, evaluation);
            }
            Ok(Err(error)) | Err(error) => {
                store_run_error(state, &run_uid, error);
            }
        });
        bridge.snapshot_value()
    }

    /// Runs the H-day natural farming comparison off the UI thread.
    pub(crate) async fn resource_long(request: Value) -> Value {
        let Some(bridge) = ProfileBridge::current() else {
            return empty_snapshot_json();
        };
        bridge.invalidate_planner_revision();
        let Some(uid) = bridge.active_uid() else {
            return bridge.snapshot_value();
        };
        let Some(db) = bridge.database().ok() else {
            bridge.with_planner(|state| {
                store_resource_long_error(state, &uid, "本机数据暂不可用".to_owned());
            });
            return bridge.snapshot_value();
        };
        let target_id = request
            .get("targetId")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let long_request =
            match bridge.with_planner(|state| prepare_resource_long(&db, state, &uid, &request)) {
                Ok(long_request) => long_request,
                Err(error) => {
                    bridge.with_planner(|state| store_resource_long_error(state, &uid, error));
                    return bridge.snapshot_value();
                }
            };
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(AtomicU64::new(0));
        bridge.with_planner(|state| {
            begin_resource_long(
                state,
                &uid,
                target_id.as_deref(),
                Arc::clone(&cancel),
                Arc::clone(&progress),
            );
        });
        let ResourceLongRequest {
            uid: run_uid,
            inventory,
            target,
            farm,
        } = long_request;
        let progress_atomic = Arc::clone(&progress);
        let cancel_control = Arc::clone(&cancel);
        let result = run_blocking(move || {
            let engine =
                ResourceEngine::baseline().map_err(|error| format!("无法载入评分表：{error}"))?;
            let callback = move |event: FarmProgress| {
                progress_atomic.store(event.fraction.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
            };
            let control = FarmControl::new()
                .with_cancel(cancel_control.as_ref())
                .with_progress(&callback);
            engine
                .farm_plan(&inventory, &target, &farm, &control)
                .map_err(|error| format!("长期刷本对照失败：{error}"))
        })
        .await;
        bridge.invalidate_planner_revision();
        let current_uid = bridge.active_uid();
        if current_uid.as_deref() != Some(run_uid.as_str()) {
            return bridge.snapshot_value();
        }
        bridge.with_planner(|state| match result {
            Ok(Ok(plan)) => {
                store_resource_long(state, &run_uid, plan);
            }
            Ok(Err(error)) | Err(error) => {
                store_resource_long_error(state, &run_uid, error);
            }
        });
        bridge.snapshot_value()
    }
}
