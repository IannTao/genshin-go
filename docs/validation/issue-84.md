# #84 游戏内代理只读枚举实机验证记录

验证日期：2026-12-06。验证对象：第一方 `cdylib` 代理（`genshin-go-agent`）在国服官服原神 `7.2.0` 上的只读枚举能力，包括 PE 构建校验、实时内存读取、解码算法、角色/圣遗物/当前装备/场景/队伍/UID 对照结果、指纹稳定性，以及离线命名管道协议、事件推送、加载路径与开关约束检查。

> 验证方式声明：本次实机数据采集严格遵守 **零注入、零写入、不联网、不重启游戏** 原则。通过管理员 PowerShell 运行 `agent` 同源 Rust 读取实现（`LiveReader<ExternalProcessMemory>`，仅以 `OpenProcess(PROCESS_VM_READ | PROCESS_QUERY_INFORMATION)` + `ReadProcessMemory` 只读外部进程内存），直接验证 `LiveSource` 的数据结构、偏移与解码逻辑；命名管道、UID/场景/队伍事件、加载路径与版本不匹配只读降级由离线自动化测试与全量 `./scripts/check-windows.ps1` 覆盖。

## 结论摘要

- 实机只读快照（PID `30788`，大世界）：`pe_timestamp=0x6AD886FB`，`uid_readable=true`，`scene_id=3`，当前队伍 4 人与游戏一致，91 名已拥有角色，2,484 件圣遗物，91 名角色均有装备映射（其中 78 名实际穿戴，共 378 件），连续两次扫描 `fingerprint_stable=true`。
- 仓库字段自洽：2,484 个实例 GUID 无重复；`config_id` 全部命中仓库内游戏数据表，部件、星级、套装与 `game-data.json` 零偏差；花的主词条恒为 `hp`、羽恒为 `atk`；装备归属双向一致（装备列表中的实例均存在，实例的 `equipped_by` 均能回指同一角色，单角色单部位无重复）。
- 与原工具参考导出对照：GGScanner（RelicService 体系 GOOD v3）2026-11-22 导出 2,528 件、378 件带装备归属；与本次快照按「套装/部位/星级/主词条/等级/锁定」六元组比对，仓库 2,382 件一致（仅快照 102 件、仅参考 146 件，符合两周正常获取与狗粮消耗）；仅比较已装备件时 368/378 一致，78 名角色的装备件数逐一相等，10 件差异来自期间换装/强化。
- 与本地应用备份对照：2026-12-05 的 GOOD v3 备份（2,511 件，无实例 GUID）与本次快照同口径比对，2,471 件完全一致；差异为 13 件仅出现在本次快照、40 件仅出现在备份。
- 锁定状态：已锁 2,306 件、未锁 178 件，与 `item+0x38` 枚举（1=未锁、2=已锁）一致。
- 锚点参考值：3 件锚点圣遗物在 GGScanner 导出中的套装、部位、等级、主词条、装备归属、锁定均一致；参考副词条已记录，但本次快照未解码副词条，无法逐值比对。
- 副词条存在验证缺口：本次快照生成于副词条修复之前，`sub_stats` 全部为空；修复后的 `RepeatedField<u32>` 解码仅由反汇编与单元测试覆盖，尚未在实机快照中复验（详见「副词条修复」一节）。

## 参考数据与核对口径

| 来源 | 位置 / 内容 | 用途 | 局限 |
|---|---|---|---|
| RelicService 本地库 | `C:\Users\tyc\Downloads\Compressed\win-x64\RelicService.db`；`relic_item`、`relic_affix`、`avatar`、`user_avatar` 等表当前均为 **0 行** | 原工具 GUID / itemId / 词条参考 | 本机库为空，未导入过仓库，无法提供 GUID 级对照 |
| 原工具 GOOD 导出 | `C:\Users\tyc\Downloads\Programs\genshin_export_2026-11-22_16-25-43.json`，`source: yas-GOODScanner`，UID `249917230`，2,528 件（378 件带 `location`） | 独立核对套装、部位、星级、主词条、副词条、等级、锁定与装备归属 | 采集于 2026-11-22，不含实例 GUID / itemId |
| 仓库游戏数据表 | `assets/game-data.json`（`artifacts[itemId] -> set/setName/slot/rarity`） | 校验快照的 `config_id` 与 `set_id`、部件、星级 | 不含实例 GUID、等级、词条数值与装备归属 |
| 本地 GOOD v3 备份 | `C:\Users\tyc\AppData\Local\Genshin-Go\inventory-backups\249917230-1A6104D5-5C33-4C68-B1E8-EAC1B67CFDD5.json`，2026-12-05 采集，2,511 件 | 独立核对套装、部位、星级、主词条、等级、锁定与总量 | GOOD v3 不含实例 GUID；本次快照无副词条，无法比对副词条 |
| 实机只读快照 | `%TEMP%\genshin_go_ro_live_verify.json` / `.txt` | GUID、itemId、装备归属、等级、锁定、指纹 | 快照生成于副词条修复前，`sub_stats` 为空 |

> 因此本次「逐项核对」由四部分组成：① 快照内部的 GUID / 装备双向一致性；② 快照与游戏数据表的 itemId→套装/部位/星级一致性；③ 快照与 2026-11-22 原工具 GOOD 导出的主词条、副词条参考、等级、锁定与装备归属对照；④ 快照与 2026-12-05 本地应用备份的总量与内容级对照。GUID 级的外部参考在本机不可用：GOOD v3 本身不含实例 GUID，且 RelicService.db 未导入数据；若后续需要严格的 RelicService 逐 GUID 对照，需先在 RelicService 中导入一次仓库后再比对。

## 实机只读对照结果（2026-12-06，PID `30788`）

执行命令（管理员 PowerShell，零注入只读外部测试 `live_ro_verify_running_process`）：

```powershell
$p=(Get-Process YuanShen -ErrorAction Stop | Select-Object -First 1).Id
$env:GENSHIN_GO_RO_PID="$p"
cargo test --locked -p genshin-go-agent -- --ignored --nocapture live_ro_verify_running_process
```

输出文件：`C:\Users\tyc\AppData\Local\Temp\genshin_go_ro_live_verify.{json,txt}`。

| # | 验证项 | 预期 | 实机只读观察 | 结论 |
|---|---|---|---|---|
| 1 | PE 构建校验与 UID / 场景 | `pe_timestamp=0x6AD886FB`，UID 与游戏一致，大世界 `scene_id=3` | `pe_timestamp=0x6AD886FB`，`uid=249***230`（`uid_readable=true`），`scene_id=3` | 通过（零注入外部只读） |
| 2 | 当前队伍（`team`） | 4 名成员 GUID 与顺序一致 | 4 人顺序精确匹配：`Mavuika`（`0xEE56F2E000F0DC6`）、`Zhongli`（`0xEE56F2E0008D70B`）、`荧`（`0xEE56F2E00000001`）、`Varesa`（`0xEE56F2E000FF0A1`） | 通过 |
| 3 | 角色列表（`characters`） | GUID 唯一；configId、名称、等级、命座、天赋与游戏一致 | 共 91 名已拥有角色（实体池 94 个，按 `NGCHJLOGLKJ+0xC8` 精确过滤 3 个非已拥有实体）；等级范围 40–90，命座 0–6；91/91 角色天赋全部解析成功（`characters_missing_talents=0`），如 Mavuika `lv=90 C2 1/10/10`、Zhongli `lv=80 C0 1/8/8`、荧 `lv=90 C6 6/8/8`、Varesa `lv=90 C2 10/4/10`、Bennett `lv=88 C6 1/3/10`、Noel `lv=90 C6 10/10/10`、Nahida `lv=90 C0 7/10/10` | 通过 |
| 4 | 圣遗物仓库（`artifacts`） | 数量、套装、部位、等级、星级、主词条、装备归属、锁定状态与指纹稳定 | 共 2,484 件（5 星 2,351 / 4 星 133；38 套；花 580 / 羽 488 / 沙 544 / 杯 443 / 冠 429）；已装备 378 件（78 名角色）；已锁定 2,306 件 / 未锁 178 件；连续二次扫描 `fingerprint_stable=true`（64 位 SHA-256 hex） | 通过（副词条见下文缺口） |
| 5 | 锚点圣遗物对照 | 逐项核对 GUID、itemId、套装、部位、等级、星级、主词条、装备归属与锁定 | 见「锚点圣遗物逐项对照」，3/3 一致 | 通过（副词条见下文缺口） |
| 6 | 当前装备（`equipment`） | 每名角色已装备部位按花/羽/沙/杯/冠返回，未装备部位不出现 | 91 名角色均有映射，78 名已穿戴角色共 378 件（Mavuika 5 件、Zhongli 4 件、荧 5 件、Varesa 5 件）；装备列表与仓库 `equipped_by` 双向一致，单角色单部位无重复，`fingerprint` 与仓库一致 | 通过 |
| 7 | 离线管道协议、事件、加载路径与开关约束 | 命名管道仅限当前用户 ACL；UID/场景/队伍变化推送事件；UID 未验证不报告可读；构建/协议不匹配进入只读；仅从启动器安装目录加载 | `cargo test --locked`、`cargo clippy`、`nsh check` 与 `./scripts/check-windows.ps1` 全绿覆盖（含 `agent` 单元测试 + 启动器 `game_proxy` 与插件门控测试） | 通过（离线自动化验证） |

### 锚点圣遗物逐项对照

参考副词条来自 2026-11-22 的 GGScanner GOOD 导出中唯一匹配该「套装/部位/等级/主词条/锁定/装备角色」的条目；本次只读快照生成于副词条修复前，`sub_stats` 为空。

| GUID | itemId | 套装 / 部位 | 等级 / 星级 | 主词条 | 参考副词条 | 参考装备归属 | 锁定 | 本次快照结论 |
|---|---|---|---|---|---|---|---|---|
| `0xEE56F2E00143B12` | 38543 | 15038 ObsidianCodex / Flower | +20 / 5★ | `hp` | `critDMG_ 20.2`、`atk_ 4.1`、`critRate_ 10.1`、`def 23` | Mavuika | 是 | GUID/itemId/套装/部位/等级/主词条/归属/锁定一致；副词条未解码 |
| `0xEE56F2E001CB442` | 46544 | 15046 DisenchantmentInDeepShadow / Flower | +16 / 5★ | `hp` | `critDMG_ 16.3`、`hp_ 4.1`、`critRate_ 5.8`、`atk 33` | Traveler（荧） | 是 | 同上 |
| `0xEE56F2E001973E0` | 38524 | 15038 ObsidianCodex / Plume | +20 / 5★ | `atk` | `eleMas 19`、`def 19`、`critDMG_ 34.2`、`critRate_ 6.2` | Mavuika | 是 | 同上 |

表中的 itemId、套装、部位、星级均与 `assets/game-data.json` 交叉核对；装备归属与 `team` / `equipment` 双向核对；主词条与部位不变量（花=`hp`、羽=`atk`）核对。

### 参考导出逐项对照

| 字段 | 参考数据（GGScanner GOOD v3） | 本次只读快照 | 结论 |
|---|---|---|---|
| 实例 GUID | GOOD v3 不含 GUID；RelicService.db 为空 | 2,484 个，全部唯一，两次扫描顺序与指纹稳定 | 无外部 GUID 对照；快照内自洽 |
| itemId / 套装 | GOOD 只有 `setKey` | 2,484 个 `config_id` 全部命中 `game-data.json`，套装、部位、星级 0 偏差 | 通过（仓库游戏数据表） |
| 主词条 | 锚点与全量均可按 GOOD key 对照 | 锚点 3/3 一致；花 580/580 为 `hp`、羽 488/488 为 `atk` | 通过 |
| 副词条 | 锚点参考值见上表；全量 GOOD 保留 roll 明细 | 本次快照 `sub_stats` 均为空 | **未验证**（快照早于修复；待实机抽查） |
| 装备归属 | 378 件带 `location`，覆盖 78 名角色 | 378 件 `equipped_by`，覆盖 78 名角色；368 件六元组一致，78 名角色件数逐一相等 | 通过（10 件差异为两周内换装/强化） |
| 等级 / 星级 / 锁定 | 2,528 件全量可对照 | 与参考六元组比对 2,382 件一致；仅快照 102 件、仅参考 146 件 | 通过（差异符合正常游戏进度） |

> 角色名书写差异（如 `Ambor`/`Amber`、`Noel`/`Noelle`、`Shougun`/`RaidenShogun`、`Yae`/`YaeMiko`、`Tohma`/`Thoma`）属于显示名来源不同，不影响以 GUID 为键的装备归属；对照时按同一角色归一后件数完全一致。

### 仓库一致性统计

| 检查项 | 结果 |
|---|---|
| 实例 GUID 唯一性 | 2,484 / 2,484 唯一，0 重复 |
| `config_id` 命中游戏数据表 | 2,484 / 2,484，0 缺失 |
| 部位 / 星级与 itemId 定义一致 | 0 处不符 |
| 套装 ID 与 itemId 归属一致 | 38 个套装，0 处冲突 |
| 花 / 羽主词条不变量 | 580 花全为 `hp`，488 羽全为 `atk` |
| 装备归属双向一致 | 0 处孤立实例，0 处指向缺失角色，0 个单角色重复部位 |
| 与 2026-11-22 GGScanner 导出全量比对 | 2,382 件六元组一致；仅快照 102 件、仅参考 146 件（两周正常增减） |
| 与 2026-11-22 GGScanner 导出已装备件比对 | 双方均 378 件；368 件一致；78 名角色件数逐一相等 |
| 与 2026-12-05 GOOD 备份六元组比对 | 2,471 件完全一致；仅快照 13 件、仅备份 40 件（正常增减与狗粮消耗） |

## 国服 7.2.0 已验证偏移与解码算法来源

所有偏移与算法均由 `YuanShen.exe`（`0x6AD886FB`）离线反汇编（`llvm-objdump`）与实机进程（PID `30788`，已登录大世界）只读探针交叉验证确认：

### 1. 全局 RVA 与 IL2CPP 元数据

| 项 | 地址 / 规则 | 用途 |
|---|---|---|
| `globalStatic` | `*(YuanShen + 0x0586B600)` | 托管静态引用根表 |
| `nativeClassNegBase` | `*(YuanShen + 0x0586E970)` | `NativeClass` 负句柄基址 |
| `sboxXorKey` | `*(u32*)(YuanShen + 0x05872D30)` | 配表 S-box XOR 密钥（实机 `0x328FC119`） |
| `poolBase` | `*(*(YuanShen + 0x05BC8AD0))` | IL2CPP 类型池基址（二次解引用，用于动态解析泛型 `Dictionary<K,V>` / `List<T>` 偏移） |
| `ReliquarySetExcelConfig` | `*(globalStatic + 0x2A548)` | 套装 ID 交叉校验表（66 条，用于反证 `setId` 字段偏移） |

### 2. 解码算法与来源

1. **配表 S-box（`COJIPHBKKGB` `u32` / `EBGBPCMHIGK` `f32`）**：
   - 表基址：`*(globalStatic + 0xE970) + 0x20`（2048 字节），来源 `0x14aef9db0` / `0x14f905250`。
   - 解码：`xored = raw ^ sboxXorKey`，按字节分四段查 `table[0x400..0x700]` 并重组；`f32` 为同一 u32 结果的 `from_bits`。
   - 实机自检：`ReliquaryAffixExcelConfig[501201] -> id=501201, propType=20, val=0.0272`；`[501221] -> propType=22, val=0.0544`；`AvatarExcelConfig[10000106] -> 10000106`。
2. **`SafeUInt32`（`AEGLMBIBKNP`，16 字节带校验和）**：
   - 16×256 查表：`*(globalStatic + 0xBED0) + 0x20`，来源 `0x14b1049f0`。
   - 解码：前 4 字节经第 8–11 行查表得到旋转密钥与掩码，旋转 12 字节载荷后异或，再用后 4 字节做校验和验证。
   - 实机自检：角色 `config_id`（`10000007`、`10000030`、`10000106`）、`skill_depot_id`（`702`、`3001`、`10601`）、`skillLevelMap` 键值全部通过校验和。
3. **`SafeDouble`（`PDJIPANHEGJ`，16 字节带校验和）**：
   - 16×256 查表：`*(globalStatic + 0x31E60) + 0x20`（行 `8..=15`），来源 `0x14a1b8bf0`（`EntityData.GetProp`）。
   - 实机自检：91 名角色 `propMap[4001]`（`PROP_LEVEL`）全部精确解出（40–90 级）。
4. **`ReliquaryExcelConfig` NativeClass 链（`DFHAIDJGOEG`）**：
   - 托管回退非空（`cfg + 0x20`）时直接读托管字段（`rank +0x78`、`equipType +0x7C`、`setId +0x88`）。
   - 否则解析 `raw_handle & !0xFF`：负句柄（bit 63=1）按 `nativeClassNegBase + signed_delta`（来源 `0x146e03316..0x146e03354`），正句柄走 `*(globalStatic + 0x8D50)` 池索引（来源 `0x146ecab40`），原生字段为 `rank +0x39`、`equipType +0x45`、`setId +0x49`。

### 3. 运行时数据链路

| 数据域 | 路径与偏移 | 说明 |
|---|---|---|
| `SingletonManager` | `*(globalStatic + 0x8D30) + 0x10` | `Dictionary<string, object>`（实机 259 个单例） |
| UID / 场景 | `HBIJFOJIFAH`：`+0x180`（`HOMIEDIPBBJ`）`+0x168` UID、`+0x1D8` UID、`+0x1D0` `scene_id` | UID 为 0 或不一致时返回 `None`（`uid_readable=false`） |
| 当前队伍 / 已拥有角色 | `NGCHJLOGLKJ`：`+0x10` 当前队伍 `List<u64>`、`+0xC8` 已拥有角色 `List<u64>` | 过滤掉实体字典中 3 个非已拥有/试用实体 |
| 角色实体 | `PIDAHDPFKBG + 0x10`（筛选 `LOPOKBINJOP`） | `config_id(+0x250)`、`skill_depot_id(+0x2B8)`、`propMap(+0x18)[4001]`、命座 `*(+0x1C0 -> +0x10 -> +0x28)`、天赋 `proudSkillLevelMap(+0x1F8)`、装备 `equipGuidList(+0x68)` |
| 圣遗物仓库 | `HDAGEENEGPJ + 0x68`（解包 `+0x10`，筛选 `CJJDJJNDMEP`） | `config_id(+0x10)`、`guid(+0x18)`、锁定状态 `*(u32*)(+0x38) == 2`（来源 `0x148fed57e`）、`relData(+0x48)`（`mainPropId +0x34`、`level = (+0x40).saturating_sub(1)`、`append_prop_id_list +0x18`）、`relCfg(+0x80)`（`rank +0x39`、`equipType +0x45`、`setId +0x49`） |
| 静态配表 | `GStatic`：`+0x179D0` 主词条、`+0x212B8` 技能库、`+0x259A0` 副词条、`+0x2A548` 套装、`+0x30870` 角色表、`+0x35470` 圣遗物表 | 全部通过动态字典布局与 S-box 解析 |

## 实机核对过程中定位并修复的字段偏差

1. **`pool0` 二次解引用**：`Il2CppInspector::new` 初始仅对 `YuanShen + 0x05BC8AD0` 做一次解引用，导致 `Entry` 类型解析失败、单例表为空；修正为二次解引用 `*(*(YuanShen + 0x05BC8AD0))` 并补充单元测试 `inspector_double_dereferences_pool0_pointer`。
2. **套装 `set_id` 偏移**：首轮验证发现 `DFHAIDJGOEG` 原生 `+0x5D` 实为 `maxLevel`（21）；经 `GStatic + 0x2A548`（`ReliquarySetExcelConfig`，66 条）交叉验证确认原生 `+0x49`（托管 `+0x88`）为真实 `setId`（如 `15038`、`15046`、`15030`、`15039`），二次实机复验 100% 命中。
3. **锁定状态编码**：反汇编 `0x148fed57e..0x148fedaa8` 确认 `CJJDJJNDMEP + 0x38` 存储由 protobuf `Equip.is_locked` 转换的枚举值（`1` = 未锁，`2` = 已锁），修正判断为 `== 2` 后二次复验准确读出 2,306 已锁 / 178 未锁。
4. **天赋等级键空间**：实机诊断确认 `LOPOKBINJOP + 0x1F8` 键为 `proudSkillGroupId`（尾数 `31` = 普攻、`32` = 战技、`39` = 爆发），修正后 91/91 名角色全部精准解析。
5. **副词条 `RepeatedField<u32>` 类名混淆（修复后待实机复验）**：二次复验中 `subs` 仍为空，排查 `CJJDJJNDMEP.GetAppendPropMap`（`0x1502eb82a..0x1502eb8af`）确认 `relData + 0x18` 的 protobuf `RepeatedField` 类名已被 Beebyte 混淆，原类名白名单拒绝了该对象；已在 `reader.rs` 改为按反汇编证实的固定布局（`_array = +0x10`，`_count = +0x18`，元素在 `array + 0x20`）直接读取，并补充 `read_repeated_field_u32_reads_obfuscated_protobuf_array` 与 `aggregate_sub_stats_preserves_order_and_sums_rolls` 单元测试覆盖。本次留存的实机快照生成于该修复之前，`sub_stats` 为空，因此 **副词条尚未在实机快照中复验**，指纹也未覆盖副词条；后续实机联调（#85/#86 真机注入链路）时应顺带抽查一条副词条明细并重新确认指纹。
6. **角色显示名说明**：自定义改名（如流浪者）取自 `HOMIEDIPBBJ + 0x40`，旅行者取自玩家昵称 `HOMIEDIPBBJ + 0x70`，其余角色当前取自 `AvatarExcelConfig + 0xC8` 图标名去前缀（如 `Mavuika`、`Zhongli`），本地化 `TextMap` 委托（`GStatic + 0x2BBF8`）留作后续增强。

## 目标构建与版本维护提示

- 客户端版本：国服官服原神 `7.2.0`（`config.ini` `[General] game_version = 7.2.0`）
- 主模块 PE `TimeDateStamp`：`0x6AD886FB`（`YuanShen.exe`，x64）
- 允许列表与失败关闭：
  - 协议握手允许列表位于 `proxy-protocol/src/lib.rs`（`SUPPORTED_GAME_BUILDS = &["7.2.0"]`）。
  - 代理实时读取模块 `agent/src/live/schema.rs` 同步钉死 `PINNED_GAME_BUILD = "7.2.0"` 与 `PINNED_PE_TIMESTAMP = 0x6AD886FB`。
  - **版本维护提示**：允许列表目前只有 `7.2.0`。后续客户端大/小版本更新后，若 `game_version` 或 PE `TimeDateStamp` 变化，代理会主动失败关闭（返回 `SourceError::UnsupportedBuild`）并保持只读，绝不以旧偏移强读内存或伪造数据；升级适配时需重新核验上述 RVA/偏移并同步更新 `SUPPORTED_GAME_BUILDS` 与 `PINNED_PE_TIMESTAMP`。

## 只读零注入声明

- 实机验证全程使用 `ExternalProcessMemory`，仅调用 `OpenProcess(PROCESS_VM_READ | PROCESS_QUERY_INFORMATION)` 与 `ReadProcessMemory`，不调用 `WriteProcessMemory`、不创建远程线程、不注入 DLL。
- 代理不联网、不抓包、不伪造服务器请求；本轮未触碰 #85 的穿戴写入路径与 #86 的实机注入回归范围。
- 快照仅写入本机临时目录（`%TEMP%\genshin_go_ro_live_verify.{json,txt}`），未修改游戏文件或账号状态。

## 全量验证记录

- `./scripts/check-windows.ps1`（退出码 0）：`cargo fmt --check`、零宽字符检查、协作与技能文档链接检查、`cargo clippy --locked --workspace --all-targets -- -D warnings`、`cargo test --locked --lib`（344 passed / 0 failed / 6 ignored）、游戏资料包投影与发布脚本离线测试、Issue 同步脚本离线测试、通用子任务发布脚本离线测试、`nsh check`、NSH 根项目检查与 `nsh test`（382 tests：376 passed / 0 failed / 6 skipped）、NSH 隔离夹具 `nsh check` 与 `nsh test`（71 tests：71 passed / 0 failed）全部通过。
- `cargo test --locked -p genshin-go-agent`：18 passed / 0 failed / 1 ignored（`live_ro_verify_running_process` 需管理员权限与运行中的游戏，已单独实机执行）。`genshin-go-proxy-protocol` 自身无单元测试，协议编解码测试位于根 crate 的 `game_proxy::protocol::tests` 并已由全量检查覆盖。
- 合并回归修复：`8c50499` 合并 `origin/main` 时遗漏了 `NamedPipeGameProxyPort::refresh` 中 `ProxyStatus -> GameProxyStatus` 的显式转换，导致工作区无法编译；已按同文件其他调用点补回 `GameProxyStatus::from(error.status())`，修正后全量检查通过。
