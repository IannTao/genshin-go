//! Growth-plan domain bridge (C4 typed contracts).
//!
//! Pure JSON projections live in `growth/projection.rs`; this module converts
//! them to `#[derive(JsObject)]` contracts and preserves the C3 revision-keyed
//! cache and save/delete notification behavior described in
//! `docs/architecture/profile-domain.md`.

use super::contracts::{
    GrowthDashboardResponse, GrowthEditorResponse, GrowthPlansResponse, GrowthPreviewRequest,
    GrowthPreviewResponse, GrowthSaveRequest, GrowthSaveResponse, GrowthSearchResponse,
    dashboard_from_value, editor_from_value, empty_dashboard_response, plans_from_value,
    preview_from_value, request_json, save_from_value, search_from_value,
};
use super::projection::{dashboard, delete, editor, preview, save, saved_plans, search};
use crate::error_text::NoticeSnapshot;
use crate::profile::cache::GrowthDashboardKey;
use crate::profile_bridge::ProfileBridge;
use crate::role_data::RoleDataChanges;
use genshin_go_core::local_db::LocalDb;
use nsh_core::prelude::*;

enum GrowthServiceError {
    Database,
    Data,
}

fn growth_services(
    bridge: &ProfileBridge,
) -> Result<(LocalDb, std::sync::Arc<crate::encyclopedia::Data>), GrowthServiceError> {
    let db = bridge
        .database()
        .map_err(|_| GrowthServiceError::Database)?;
    let data = bridge.encyclopedia_data().ok_or(GrowthServiceError::Data)?;
    Ok((db, data))
}

fn notify_growth_changed(bridge: &ProfileBridge, response: &GrowthSaveResponse) {
    if response.ok {
        bridge.revisions().notify(RoleDataChanges::growth_only());
    }
}

fn plans_error(message: &str) -> GrowthPlansResponse {
    GrowthPlansResponse {
        ok: false,
        error: Some(message.to_owned()),
        kind: None,
        subject: None,
        prefix: None,
        uid: None,
        page_size: None,
        items: Vec::new(),
        total: 0.0,
    }
}

fn search_error(message: &str) -> GrowthSearchResponse {
    GrowthSearchResponse {
        ok: false,
        error: Some(message.to_owned()),
        kind: None,
        subject: None,
        prefix: None,
        query: None,
        page: None,
        page_count: None,
        total: None,
        items: Vec::new(),
    }
}

fn editor_error(message: &str) -> GrowthEditorResponse {
    GrowthEditorResponse {
        ok: false,
        error: Some(message.to_owned()),
        kind: None,
        key: None,
        name: None,
        description: None,
        current: Vec::new(),
        target: Vec::new(),
        field_keys: Vec::new(),
        field_labels: Vec::new(),
    }
}

fn preview_error(message: &str) -> GrowthPreviewResponse {
    GrowthPreviewResponse {
        ok: false,
        error: Some(message.to_owned()),
        ..GrowthPreviewResponse::default()
    }
}

fn save_error(message: &str) -> GrowthSaveResponse {
    GrowthSaveResponse {
        ok: false,
        error: None,
        notice: NoticeSnapshot {
            tone: "danger".to_owned(),
            message: message.to_owned(),
        },
    }
}

/// Independent growth-plan domain bridge.
#[module]
pub struct NativeGrowth;

#[module]
#[expect(
    clippy::needless_pass_by_value,
    reason = "native module actions receive request arguments by value from TSX"
)]
impl NativeGrowth {
    /// Projects the full growth dashboard for the active UID and plan kinds.
    pub(crate) fn dashboard(uid: String) -> GrowthDashboardResponse {
        let Some(bridge) = ProfileBridge::current() else {
            return empty_dashboard_response(false, Some("unavailable".to_owned()));
        };
        #[cfg(feature = "fixture")]
        bridge.observers().growth_dashboard_request();
        bridge.refresh_data_revision();
        if uid.trim().is_empty() {
            return empty_dashboard_response(true, None);
        }
        let (db, data) = match growth_services(&bridge) {
            Ok(services) => services,
            Err(GrowthServiceError::Database) => {
                return empty_dashboard_response(false, Some("本地数据服务不可用".to_owned()));
            }
            Err(GrowthServiceError::Data) => {
                return empty_dashboard_response(
                    false,
                    Some("游戏资料包数据不可用，无法汇总养成计划".to_owned()),
                );
            }
        };
        let stamp = bridge.revisions().stamp();
        let key = GrowthDashboardKey {
            uid: uid.clone(),
            roster_revision: stamp.roster,
            growth_revision: stamp.growth,
            inventory_revision: stamp.inventory,
            data: stamp.data,
            local_day: chrono::Local::now().date_naive().to_string(),
        };
        let cached = bridge
            .snapshot_cache()
            .growth_dashboard(key, || dashboard(&db, &data, &uid));
        dashboard_from_value(&cached)
    }

    /// Deletes one saved growth plan for the active bridge database.
    pub(crate) fn delete(
        kind: String,
        key: String,
        uid: String,
        _cx: &mut ModuleCx,
    ) -> GrowthSaveResponse {
        delete_plan(&kind, &key, &uid)
    }

    /// Lists saved growth plans for one explicit UID and plan kind.
    pub(crate) fn plans(kind: String, uid: String) -> GrowthPlansResponse {
        let Some(bridge) = ProfileBridge::current() else {
            return plans_error("unavailable");
        };
        #[cfg(feature = "fixture")]
        bridge.observers().growth_plans_request();
        if uid.trim().is_empty() {
            return GrowthPlansResponse {
                ok: true,
                error: None,
                kind: None,
                subject: None,
                prefix: None,
                uid: None,
                page_size: Some(8.0),
                items: Vec::new(),
                total: 0.0,
            };
        }
        let (db, data) = match growth_services(&bridge) {
            Ok(services) => services,
            Err(GrowthServiceError::Database) => return plans_error("本机数据暂不可用"),
            Err(GrowthServiceError::Data) => {
                return plans_error("游戏资料包暂不可用，无法读取成长规划");
            }
        };
        let value = saved_plans(&db, &data, &uid, &kind);
        plans_from_value(&value)
    }

    /// Filters one growth catalog picker page by name or ID.
    pub(crate) fn search(kind: String, query: String, page: u32) -> GrowthSearchResponse {
        let Some(bridge) = ProfileBridge::current() else {
            return search_error("unavailable");
        };
        let Some(data) = bridge.encyclopedia_data() else {
            return search_error("游戏资料包暂不可用，无法读取养成规则");
        };
        let value = search(&data, &kind, &query, page as usize);
        search_from_value(&value)
    }

    /// Returns metadata and initial input values for one growth editor item.
    pub(crate) fn editor(kind: String, key: String, uid: String) -> GrowthEditorResponse {
        let Some(bridge) = ProfileBridge::current() else {
            return editor_error("unavailable");
        };
        if uid.trim().is_empty() {
            return editor_error("尚未选择游戏 UID");
        }
        let (db, data) = match growth_services(&bridge) {
            Ok(services) => services,
            Err(GrowthServiceError::Database) => return editor_error("本机数据暂不可用"),
            Err(GrowthServiceError::Data) => {
                return editor_error("游戏资料包暂不可用，无法读取成长规划");
            }
        };
        let value = editor(&db, &data, &uid, &kind, &key);
        editor_from_value(&value)
    }

    /// Calculates requirements, stock gaps and material links for one draft.
    pub(crate) fn preview(request: GrowthPreviewRequest) -> GrowthPreviewResponse {
        let Some(bridge) = ProfileBridge::current() else {
            return preview_error("unavailable");
        };
        let uid = request.uid.clone();
        if uid.trim().is_empty() {
            return preview_error("尚未选择游戏 UID");
        }
        let (db, data) = match growth_services(&bridge) {
            Ok(services) => services,
            Err(GrowthServiceError::Database) => return preview_error("本机数据暂不可用"),
            Err(GrowthServiceError::Data) => {
                return preview_error("游戏资料包暂不可用，无法读取成长规划");
            }
        };
        let value = preview(&db, &data, &uid, &request_json(&request));
        preview_from_value(&value)
    }

    /// Validates and saves one growth plan draft.
    pub(crate) fn save(request: GrowthSaveRequest, _cx: &mut ModuleCx) -> GrowthSaveResponse {
        save_plan(&request)
    }
}

/// Deletes one saved growth plan and notifies the shared growth revision.
pub(crate) fn delete_plan(kind: &str, key: &str, uid: &str) -> GrowthSaveResponse {
    let Some(bridge) = ProfileBridge::current() else {
        return save_error("unavailable");
    };
    bridge.refresh_data_revision();
    let (db, data) = match growth_services(&bridge) {
        Ok(services) => services,
        Err(GrowthServiceError::Database) => return save_error("本地数据服务不可用"),
        Err(GrowthServiceError::Data) => {
            return save_error("游戏资料包数据不可用，无法删除养成计划");
        }
    };
    let value = delete(&db, &data, uid, kind, key);
    let response = save_from_value(&value);
    notify_growth_changed(&bridge, &response);
    response
}

/// Validates, saves one growth plan draft and notifies the shared growth revision.
pub(crate) fn save_plan(request: &GrowthSaveRequest) -> GrowthSaveResponse {
    let Some(bridge) = ProfileBridge::current() else {
        return save_error("unavailable");
    };
    bridge.refresh_data_revision();
    if request.uid.trim().is_empty() {
        return save_error("尚未选择游戏 UID");
    }
    let (db, data) = match growth_services(&bridge) {
        Ok(services) => services,
        Err(GrowthServiceError::Database) => return save_error("本机数据暂不可用"),
        Err(GrowthServiceError::Data) => {
            return save_error("游戏资料包暂不可用，无法读取成长规划");
        }
    };
    let value = save(&db, &data, &request.uid, &request_json(request));
    let response = save_from_value(&value);
    notify_growth_changed(&bridge, &response);
    response
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::super::projection::{
        catalog, craft_conversion_json, dashboard, material_row_json, search,
    };
    use crate::encyclopedia::{Data, bundled_bytes};
    use crate::growth::{CapturedStock, Kind, Plan, Progress, requirements, store};
    use crate::inventory::archive::Inventory;
    use genshin_go_core::local_db::TempDb;
    use std::collections::BTreeMap;

    fn data() -> Result<Data, String> {
        Data::parse(&bundled_bytes()?)
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one model fixture covers weapon phase bounds, quest levels and experience-book rounding together"
    )]
    fn growth_plan_model_covers_weapon_phases_quest_levels_and_exp_rounding() -> Result<(), String>
    {
        let data = data()?;
        let weapons = catalog(Kind::Weapon, &data);
        let dull = weapons
            .items
            .iter()
            .find(|item| item.key == "11101")
            .ok_or("missing Dull Blade fixture")?;
        let plan = Plan {
            current: Progress {
                level: 60,
                phase: 3,
                talents: None,
            },
            target: Progress {
                level: 60,
                phase: 4,
                talents: None,
            },
        };
        let weapon_requirements = requirements(&weapons, dull, plan)?;
        assert_eq!(weapon_requirements.experience.rounded, 0);
        let counts = weapon_requirements
            .materials
            .values()
            .copied()
            .collect::<Vec<_>>();
        assert!(counts.contains(&10_000), "{counts:?}");
        assert!(counts.contains(&1), "{counts:?}");
        let bad_level = Plan {
            target: Progress {
                level: 71,
                phase: 4,
                talents: None,
            },
            ..plan
        };
        let error = requirements(&weapons, dull, bad_level)
            .err()
            .ok_or("expected phase level error")?;
        assert!(error.contains("60 至 70"), "{error}");
        let bad_phase = Plan {
            target: Progress {
                level: 60,
                phase: 5,
                talents: None,
            },
            ..plan
        };
        let error = requirements(&weapons, dull, bad_phase)
            .err()
            .ok_or("expected phase error")?;
        assert!(error.contains("0 至 4"), "{error}");

        let exaiphanes = weapons
            .items
            .iter()
            .find(|item| item.key == "11521")
            .ok_or("missing Exaiphanes Blade fixture")?;
        let initial = Plan::new(exaiphanes);
        let wrong_level = Plan {
            target: Progress {
                level: initial.current.level,
                phase: 2,
                talents: None,
            },
            ..initial
        };
        let error = requirements(&weapons, exaiphanes, wrong_level)
            .err()
            .ok_or("expected quest level error")?;
        assert!(error.contains("40"), "{error}");
        let quest_plan = Plan {
            target: Progress {
                level: 40,
                phase: 2,
                talents: None,
            },
            ..initial
        };
        let quest = requirements(&weapons, exaiphanes, quest_plan)?;
        assert_eq!(quest.experience.rounded, 0);
        assert!(quest.materials.is_empty(), "{:?}", quest.materials);

        let characters = catalog(Kind::Character, &data);
        let amber = characters
            .items
            .iter()
            .find(|item| item.key == "10000021")
            .ok_or("missing Amber fixture")?;
        let amber_plan = Plan {
            current: Plan::new(amber).current,
            target: Progress {
                level: 22,
                phase: 1,
                talents: Some([1, 1, 1]),
            },
        };
        let growth = requirements(&characters, amber, amber_plan)?;
        assert_eq!(growth.experience.needed, 151_850);
        assert_eq!(growth.experience.rounded, 153_000);
        assert!(
            growth
                .materials
                .get(&crate::growth::MORA)
                .copied()
                .is_some_and(|mora| mora >= 30_370)
        );
        Ok(())
    }

    #[test]
    fn craft_conversion_reports_three_to_one_ratio_and_sufficient_stock() -> Result<(), String> {
        let data = data()?;
        let mut counts = BTreeMap::new();
        counts.insert(104_301, 99);
        let stock = CapturedStock {
            captured_at: String::new(),
            counts,
        };
        let conversion =
            craft_conversion_json(&data, Some(&stock), 104_302, "「自由」的指引", 0, 11)
                .ok_or("expected craft conversion for GuideToFreedom")?;
        assert_eq!(conversion["consume"], 33);
        assert_eq!(conversion["yield"], 11);
        assert_eq!(conversion["enough"], true);
        assert_eq!(conversion["gapAfterCraft"], 0);
        assert!(
            conversion["detail"].as_str().is_some_and(
                |text| text.contains("合成 ×33 → ×11") && text.contains("合成后已足够")
            )
        );
        let row = material_row_json(&data, Some(&stock), 104_302, 11);
        assert_eq!(row["crafted"], true);
        assert_eq!(row["gapAfterCraft"], 0);
        assert_eq!(row["icon"]["kind"], "item");
        assert!(row["craft"].is_object());
        Ok(())
    }

    #[test]
    fn search_projects_character_and_weapon_icons() -> Result<(), String> {
        let data = data()?;
        let character = search(&data, "character", "安柏", 0);
        assert_eq!(character["ok"], true);
        let amber = character["items"]
            .as_array()
            .and_then(|items| items.iter().find(|item| item["name"] == "安柏"))
            .ok_or("amber search item")?;
        assert_eq!(amber["icon"]["kind"], "character");
        assert_eq!(amber["icon"]["key"], "Amber");
        assert_eq!(amber["icon"]["rarity"], 4);
        let weapon = search(&data, "weapon", "无锋剑", 0);
        let dull = weapon["items"]
            .as_array()
            .and_then(|items| items.iter().find(|item| item["name"] == "无锋剑"))
            .ok_or("dull blade search item")?;
        assert_eq!(dull["icon"]["kind"], "weapon");
        assert_eq!(dull["icon"]["key"], "DullBlade");
        assert_eq!(dull["icon"]["rarity"], 1);
        Ok(())
    }

    #[test]
    fn dashboard_aggregates_summary_today_and_upgradeable_plans() -> Result<(), String> {
        let temp = TempDb::with_uids("growth-dashboard", &["123456789"])?;
        let data = data()?;
        let uid = "123456789";
        let materials = BTreeMap::from([
            ("Mora".to_owned(), 7_000_000),
            ("HerosWit".to_owned(), 240),
            ("AgnidusAgateSliver".to_owned(), 1),
            ("AgnidusAgateFragment".to_owned(), 9),
            ("AgnidusAgateChunk".to_owned(), 9),
            ("AgnidusAgateGemstone".to_owned(), 3),
            ("WindwheelAster".to_owned(), 60),
            ("EverflameSeed".to_owned(), 20),
            ("GoldenRavenInsignia".to_owned(), 24),
        ]);
        let inventory = Inventory {
            weapons: Vec::new(),
            artifacts: Vec::new(),
            materials,
        };
        crate::inventory::save_captured_inventory(&temp, uid, &inventory, 1_760_000_000_000)?;
        store::save(
            &temp,
            uid,
            Kind::Character,
            "10000032",
            Plan {
                current: Progress {
                    level: 80,
                    phase: 5,
                    talents: Some([8, 8, 8]),
                },
                target: Progress {
                    level: 90,
                    phase: 6,
                    talents: Some([9, 9, 9]),
                },
            },
        )?;
        let dashboard = dashboard(&temp, &data, uid);
        assert_eq!(dashboard["ok"], true);
        let plans = dashboard["plans"]["character"]
            .as_array()
            .ok_or("character plans array")?;
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0]["name"], "班尼特");
        assert_eq!(plans[0]["ready"], true);
        assert_eq!(
            plans[0]["current"].as_array().map(Vec::len),
            Some(5),
            "inline growth steps need the full current field vector"
        );
        assert_eq!(
            plans[0]["target"].as_array().map(Vec::len),
            Some(5),
            "inline growth steps need the full target field vector"
        );
        let materials = plans[0]["materials"].as_array().ok_or("plan materials")?;
        assert!(
            materials
                .iter()
                .any(|row| row["craft"]["enough"] == true && row["crafted"] == true),
            "expected a craft-covered ascension material"
        );
        let summary = dashboard["summary"]["rows"]
            .as_array()
            .ok_or("summary rows")?;
        assert!(summary.iter().any(|row| row["isMora"] == true));
        assert!(summary.iter().any(|row| row["isExperience"] == true));
        assert!(
            summary
                .iter()
                .any(|row| { row["isMora"] == false && row["isExperience"] == false })
        );
        assert!(summary.iter().any(|row| {
            row["name"] == "燃愿玛瑙" && row["craft"].is_object() && row["gapAfterCraft"] == 0
        }));
        assert!(
            dashboard["upgradeable"]
                .as_array()
                .is_some_and(|items| items.iter().any(|item| item["key"] == "10000032")),
            "expected the ready plan in the upgradeable card"
        );
        assert_eq!(
            dashboard["today"]["weekdays"].as_array().map(Vec::len),
            Some(7)
        );
        let weekday = dashboard["today"]["weekday"].as_u64().ok_or("weekday")?;
        assert!(weekday < 7);
        let label = dashboard["today"]["weekdayLabel"]
            .as_str()
            .ok_or("weekday label")?;
        assert!(["周一", "周二", "周三", "周四", "周五", "周六", "周日"].contains(&label));
        Ok(())
    }
}
