//! `MiYouShe` growth-calculator material sync protocol.
//!
//! The calculator endpoints accept the authorized Cookie header and return the
//! player's owned materials for the verified UID. This module only translates
//! those replies into GOOD material keys; player-facing text stays here.

use crate::encyclopedia::{Category as EncyclopediaCategory, Data};
use crate::model::VerifiedAccount;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
    time::Duration,
};

use super::Transport;

const AVATAR_LIST_URL: &str =
    "https://api-takumi.mihoyo.com/event/e20200928calculate/v1/avatar/list";
const WEAPON_LIST_URL: &str =
    "https://api-takumi.mihoyo.com/event/e20200928calculate/v1/weapon/list";
const BATCH_COMPUTE_URL: &str =
    "https://api-takumi.mihoyo.com/event/e20200928calculate/v3/batch_compute";
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";
const REFERER: &str = "https://webstatic.mihoyo.com";
const OFFICIAL_REGION: &str = "cn_gf01";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_REPLY_BYTES: usize = 12 * 1024 * 1024;
const TRAVELER_IDS: [i64; 2] = [10_000_005, 10_000_007];

/// Preloaded credentials for one `MiYouShe` calculator material sync.
#[derive(Clone)]
pub struct MaterialSyncRequest {
    /// Verified game account that owns the materials.
    pub account: VerifiedAccount,
    /// Web Cookie header used for the calculator endpoints.
    pub web_cookie: String,
    /// Active typed game pack used to reverse internal material IDs into GOOD keys.
    pub data: Option<Arc<Data>>,
}

#[derive(Deserialize)]
struct AvatarListData {
    list: Vec<AvatarEntry>,
}

#[derive(Deserialize)]
struct AvatarEntry {
    id: i64,
    #[serde(default)]
    name: String,
    weapon_cat_id: i64,
    #[serde(default)]
    skill_list: Vec<SkillEntry>,
}

#[derive(Deserialize)]
struct SkillEntry {
    group_id: i64,
    #[serde(default)]
    max_level: u8,
}

#[derive(Deserialize)]
struct WeaponListData {
    list: Vec<WeaponEntry>,
}

#[derive(Deserialize)]
struct WeaponEntry {
    id: i64,
    weapon_cat_id: i64,
    #[serde(default)]
    weapon_level: u8,
    #[serde(default)]
    max_level: u8,
}

#[derive(Deserialize)]
struct ComputeData {
    #[serde(default)]
    has_user_info: bool,
    #[serde(default)]
    overall_consume: Vec<ConsumeEntry>,
    #[serde(default)]
    available_material: Vec<AvailableEntry>,
}

#[derive(Deserialize)]
struct ConsumeEntry {
    id: i32,
    num: u32,
    lack_num: u32,
}

#[derive(Deserialize)]
struct AvailableEntry {
    id: i32,
    num: u32,
}

struct SyncedMaterials {
    good_materials: BTreeMap<String, u32>,
    #[cfg(test)]
    unmapped_count: usize,
}

fn remote_failure(failure: &super::Failure) -> String {
    match failure {
        super::Failure::Timeout => "连接米游社养成计算器超时，请重试".into(),
        super::Failure::Authorization => "米游社授权已失效，请重新扫码".into(),
        super::Failure::Cookie => "米游社授权格式无效，请重新扫码".into(),
        super::Failure::Network => "网络失败：无法连接米游社养成计算器".into(),
        super::Failure::Http(status) if super::is_timeout_status(*status) => {
            "米游社养成计算器响应超时，请重试".into()
        }
        super::Failure::Http(status) => {
            format!("米游社养成计算器请求失败（HTTP {status}）")
        }
        super::Failure::TooLarge => "米游社养成计算器响应过大".into(),
        super::Failure::Format => "米游社养成计算器响应格式异常".into(),
        super::Failure::MissingCode => "米游社养成计算器响应缺少状态码".into(),
        super::Failure::Verification(1034) => "米游社要求安全验证，请在米游社完成验证后重试".into(),
        super::Failure::Verification(code) => {
            format!("米游社要求安全验证（服务代码 {code}），请稍后重试")
        }
        super::Failure::Client | super::Failure::Signing => {
            "网络失败：无法连接米游社养成计算器".into()
        }
    }
}

async fn post_json(
    transport: &dyn Transport,
    url: &str,
    cookie: &str,
    body: &Value,
) -> Result<Value, String> {
    let request_bytes =
        serde_json::to_string(body).map_err(|_| "无法构造米游社养成计算器请求".to_owned())?;
    let headers = [
        ("user-agent", USER_AGENT),
        ("referer", REFERER),
        ("content-type", "application/json"),
    ];
    let payload = transport
        .send(super::Request {
            method: super::Method::Post,
            url,
            headers: &headers,
            body: Some(&request_bytes),
            cookie: Some(cookie),
            timeout: REQUEST_TIMEOUT,
            limit: MAX_REPLY_BYTES,
        })
        .await
        .map_err(|failure| remote_failure(&failure))?;
    match super::classify(&payload).map_err(|failure| remote_failure(&failure))? {
        super::Outcome::Success => Ok(payload["data"].clone()),
        super::Outcome::Rejected(code) => {
            Err(format!("米游社养成计算器拒绝请求（服务代码 {code}）"))
        }
    }
}

fn build_compute_items(avatars: &[AvatarEntry], weapons: &[WeaponEntry]) -> Vec<Value> {
    let mut by_category: HashMap<i64, Vec<&WeaponEntry>> = HashMap::new();
    for weapon in weapons {
        by_category
            .entry(weapon.weapon_cat_id)
            .or_default()
            .push(weapon);
    }
    let mut cursor: HashMap<i64, usize> = HashMap::new();
    let mut items = Vec::new();
    for avatar in avatars {
        if avatar.name == "旅行者" || TRAVELER_IDS.contains(&avatar.id) {
            continue;
        }
        let skills: Vec<Value> = avatar
            .skill_list
            .iter()
            .filter(|skill| skill.max_level > 1)
            .map(|skill| {
                json!({
                    "id": skill.group_id,
                    "level_current": 1,
                    "level_target": skill.max_level.min(10),
                })
            })
            .collect();
        if skills.is_empty() {
            continue;
        }
        let mut entry = json!({
            "avatar_id": avatar.id,
            "avatar_level_current": 1,
            "avatar_level_target": 90,
            "skill_list": skills,
        });
        if let Some(pool) = by_category.get(&avatar.weapon_cat_id)
            && !pool.is_empty()
        {
            let index = cursor.entry(avatar.weapon_cat_id).or_insert(0);
            let weapon = pool[*index % pool.len()];
            *index += 1;
            let target = if weapon.max_level > 0 {
                weapon.max_level
            } else if weapon.weapon_level <= 2 {
                70
            } else {
                90
            };
            entry["weapon"] = json!({
                "id": weapon.id,
                "level_current": 1,
                "level_target": target,
            });
        }
        items.push(entry);
    }
    items
}

fn parse_compute_materials(data: &Data, compute: &ComputeData) -> Result<SyncedMaterials, String> {
    if !compute.has_user_info {
        return Err("米游社未返回当前 UID 的背包材料数据，请检查米游社角色绑定后重试".into());
    }
    let mut raw_owned: BTreeMap<i32, u32> = BTreeMap::new();
    for item in &compute.overall_consume {
        let owned = item.num.saturating_sub(item.lack_num);
        if owned > 0 {
            raw_owned
                .entry(item.id)
                .and_modify(|current| *current = (*current).max(owned))
                .or_insert(owned);
        }
    }
    for item in &compute.available_material {
        if item.num > 0 {
            raw_owned.insert(item.id, item.num);
        } else {
            raw_owned.remove(&item.id);
        }
    }
    let mut good_materials = BTreeMap::new();
    #[cfg(test)]
    let mut unmapped_count = 0;
    for (id, count) in raw_owned {
        let Some(entry) = data.by_internal_id(EncyclopediaCategory::Materials, i64::from(id))
        else {
            #[cfg(test)]
            {
                unmapped_count += 1;
            }
            continue;
        };
        let Some(material) = data.material(entry) else {
            #[cfg(test)]
            {
                unmapped_count += 1;
            }
            continue;
        };
        good_materials.insert(material.key.as_str().to_owned(), count);
    }
    Ok(SyncedMaterials {
        good_materials,
        #[cfg(test)]
        unmapped_count,
    })
}

async fn fetch_compute_data(
    transport: &dyn Transport,
    cookie: &str,
    uid: &str,
) -> Result<ComputeData, String> {
    let avatar_data: AvatarListData = serde_json::from_value(
        post_json(
            transport,
            AVATAR_LIST_URL,
            cookie,
            &json!({ "page": 1, "size": 1000, "is_all": true }),
        )
        .await?,
    )
    .map_err(|_| "米游社角色列表格式异常")?;
    let weapon_data: WeaponListData = serde_json::from_value(
        post_json(
            transport,
            WEAPON_LIST_URL,
            cookie,
            &json!({ "page": 1, "size": 1000, "weapon_levels": [1, 2, 3, 4, 5] }),
        )
        .await?,
    )
    .map_err(|_| "米游社武器列表格式异常")?;
    let items = build_compute_items(&avatar_data.list, &weapon_data.list);
    if items.is_empty() {
        return Err("未从米游社获取到可计算的养成目录".into());
    }
    serde_json::from_value(
        post_json(
            transport,
            BATCH_COMPUTE_URL,
            cookie,
            &json!({
                "items": items,
                "region": OFFICIAL_REGION,
                "uid": uid,
            }),
        )
        .await?,
    )
    .map_err(|_| "米游社养成计算结果格式异常".into())
}

/// Fetches the authorized UID's growth materials from the `MiYouShe` calculator.
pub async fn fetch_materials(
    transport: &dyn Transport,
    request: MaterialSyncRequest,
) -> Result<BTreeMap<String, u32>, String> {
    let data = request
        .data
        .clone()
        .ok_or("游戏资料包暂不可用，无法反查材料键")?;
    let compute_data =
        fetch_compute_data(transport, &request.web_cookie, &request.account.uid).await?;
    Ok(parse_compute_materials(data.as_ref(), &compute_data)?.good_materials)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_shared_failures_to_calculator_messages() {
        assert_eq!(
            remote_failure(&super::super::Failure::Http(504)),
            "米游社养成计算器响应超时，请重试"
        );
        assert_eq!(
            remote_failure(&super::super::Failure::Http(500)),
            "米游社养成计算器请求失败（HTTP 500）"
        );
        assert_eq!(
            remote_failure(&super::super::Failure::Authorization),
            "米游社授权已失效，请重新扫码"
        );
        assert_eq!(
            remote_failure(&super::super::Failure::Verification(1034)),
            "米游社要求安全验证，请在米游社完成验证后重试"
        );
        assert_eq!(
            remote_failure(&super::super::Failure::Verification(-1)),
            "米游社要求安全验证（服务代码 -1），请稍后重试"
        );
    }

    #[test]
    fn builds_compute_items_skipping_traveler_and_rotating_weapons() {
        let avatars = vec![
            AvatarEntry {
                id: 10_000_005,
                name: "旅行者".into(),
                weapon_cat_id: 1,
                skill_list: vec![SkillEntry {
                    group_id: 1,
                    max_level: 10,
                }],
            },
            AvatarEntry {
                id: 10_000_021,
                name: "安柏".into(),
                weapon_cat_id: 12,
                skill_list: vec![
                    SkillEntry {
                        group_id: 211,
                        max_level: 10,
                    },
                    SkillEntry {
                        group_id: 214,
                        max_level: 1,
                    },
                ],
            },
            AvatarEntry {
                id: 10_000_022,
                name: "温迪".into(),
                weapon_cat_id: 12,
                skill_list: vec![SkillEntry {
                    group_id: 221,
                    max_level: 10,
                }],
            },
        ];
        let weapons = vec![
            WeaponEntry {
                id: 15_101,
                weapon_cat_id: 12,
                weapon_level: 1,
                max_level: 70,
            },
            WeaponEntry {
                id: 15_501,
                weapon_cat_id: 12,
                weapon_level: 5,
                max_level: 90,
            },
        ];
        let items = build_compute_items(&avatars, &weapons);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["avatar_id"], 10_000_021);
        assert_eq!(items[0]["skill_list"].as_array().map(Vec::len), Some(1));
        assert_eq!(items[0]["weapon"]["id"], 15_101);
        assert_eq!(items[0]["weapon"]["level_target"], 70);
        assert_eq!(items[1]["weapon"]["id"], 15_501);
        assert_eq!(items[1]["weapon"]["level_target"], 90);
    }

    #[test]
    fn maps_calculator_materials_through_the_runtime_pack_and_rejects_missing_user_info()
    -> Result<(), String> {
        let data = Data::parse(include_bytes!("../../../../assets/encyclopedia-v3.json"))?;
        let unauthorized = ComputeData {
            has_user_info: false,
            overall_consume: vec![],
            available_material: vec![],
        };
        assert!(parse_compute_materials(&data, &unauthorized).is_err());

        let material_id = |key: &str| -> Result<i32, String> {
            let entry = data
                .by_good_key(key)
                .ok_or_else(|| format!("missing {key} in runtime pack"))?;
            let id = data
                .internal_id(entry)
                .ok_or_else(|| format!("missing internal ID for {key}"))?;
            i32::try_from(id).map_err(|_| format!("{key} ID does not fit i32"))
        };
        let mora = material_id("Mora")?;
        let wolfhook = material_id("Wolfhook")?;
        let agnidus = material_id("AgnidusAgateSliver")?;
        let compute = ComputeData {
            has_user_info: true,
            overall_consume: vec![
                ConsumeEntry {
                    id: mora,
                    num: 1_000_000,
                    lack_num: 200_000,
                },
                ConsumeEntry {
                    id: wolfhook,
                    num: 168,
                    lack_num: 168,
                },
                ConsumeEntry {
                    id: agnidus,
                    num: 18,
                    lack_num: 0,
                },
                ConsumeEntry {
                    id: 999_999,
                    num: 10,
                    lack_num: 2,
                },
            ],
            available_material: vec![
                AvailableEntry {
                    id: wolfhook,
                    num: 42,
                },
                AvailableEntry {
                    id: agnidus,
                    num: 375,
                },
            ],
        };
        let synced = parse_compute_materials(&data, &compute)?;
        assert_eq!(synced.good_materials.get("Mora"), Some(&800_000));
        assert_eq!(synced.good_materials.get("Wolfhook"), Some(&42));
        assert_eq!(synced.good_materials.get("AgnidusAgateSliver"), Some(&375));
        assert!(
            !synced
                .good_materials
                .contains_key("VarunadaLazuriteFragment")
        );
        assert_eq!(synced.unmapped_count, 1);
        Ok(())
    }
}
