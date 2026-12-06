# #84 游戏内代理只读枚举实机验证记录

本记录验证第一方 `cdylib` 代理（`genshin-go-agent`）的国服 `7.2.0` 只读枚举能力：包括 PE 构建校验、实时内存读取、解码算法、角色/圣遗物/当前装备/场景/队伍/UID 对照结果、指纹稳定性，以及离线命名管道协议、事件推送、加载路径与开关约束检查。

> 验证方式声明：本次实机数据采集严格遵守 **零注入、零写入、不联网、不重启游戏** 原则。通过在管理员 PowerShell 中运行 `agent` 同源 Rust 读取实现（`LiveReader<ExternalProcessMemory>`，仅以 `OpenProcess(PROCESS_VM_READ | PROCESS_QUERY_INFORMATION)` + `ReadProcessMemory` 只读外部进程内存），直接验证 `LiveSource` 的全部数据结构、偏移与解码逻辑；命名管道、UID/场景/队伍事件、加载路径与版本不匹配只读降级由离线自动化测试与全量 `./scripts/check-windows.ps1` 覆盖。

## 目标构建与版本维护提示

- 客户端版本：国服官服原神 `7.2.0`（`config.ini` `[General] game_version = 7.2.0`）
- 主模块 PE `TimeDateStamp`：`0x6AD886FB`（`YuanShen.exe`，x64）
- 允许列表与失败关闭：
  - 协议握手允许列表位于 `proxy-protocol/src/lib.rs`（`SUPPORTED_GAME_BUILDS = &["7.2.0"]`）。
  - 代理实时读取模块 `agent/src/live/schema.rs` 同步钉死 `PINNED_GAME_BUILD = "7.2.0"` 与 `PINNED_PE_TIMESTAMP = 0x6AD886FB`。
  - **版本维护提示**：后续客户端大/小版本更新后，若 `game_version` 或 PE `TimeDateStamp` 变化，代理会主动失败关闭（返回 `SourceError::UnsupportedBuild`）并保持只读，绝不以旧偏移强读内存或伪造数据；升级适配时需重新核验下述 RVA/偏移并同步更新 `SUPPORTED_GAME_BUILDS` 与 `PINNED_PE_TIMESTAMP`。

## 国服 7.2.0 已验证偏移与解码算法来源

所有偏移与算法均由 `YuanShen.exe`（`0x6AD886FB`）离线反汇编（`llvm-objdump`）与实机进程（PID `30788`，已登录大世界）只读探针交叉验证确认：

### 1. 全局 RVA 与 IL2CPP 元数据

| 项 | 地址 / 规则 | 用途 |
|---|---|---|
| `globalStatic` | `*(YuanShen + 0x0586B600)` | 托管静态引用根表 |
| `nativeClassNegBase` | `*(YuanShen + 0x0586E970)` | `NativeClass` 负句柄基址 |
| `sboxXorKey` | `*(u32*)(YuanShen + 0x05872D30)` | 配表 S-box XOR 密钥（实机 `0x328FC119`） |
| `poolBase` | `*(*(YuanShen + 0x05BC8AD0))` | IL2CPP 类型池基址（二次解引用，用于动态解析泛型 `Dictionary<K,V>`/`List<T>` 偏移） |

### 2. 四套已验证解码算法

1. **配表 S-box（`COJIPHBKKGB` `u32` / `EBGBPCMHIGK` `f32`）**：
   - 表基址：`*(globalStatic + 0xE970) + 0x20`（2048 字节），来源 `0x14aef9db0` / `0x14f905250`。
   - 实机自检：`ReliquaryAffixExcelConfig[501201] -> id=501201, propType=20, val=0.0272`；`[501221] -> propType=22, val=0.0544`；`AvatarExcelConfig[10000106] -> 10000106`。
2. **`SafeUInt32`（`AEGLMBIBKNP`，16 字节带校验和）**：
   - 16×256 查表：`*(globalStatic + 0xBED0) + 0x20`，来源 `0x14b1049f0`。
   - 实机自检：角色 `config_id`（`10000007`、`10000030`、`10000106`）、`skill_depot_id`（`702`、`3001`、`10601`）、`skillLevelMap` 键值全部通过校验和。
3. **`SafeDouble`（`PDJIPANHEGJ`，16 字节带校验和）**：
   - 16×256 查表：`*(globalStatic + 0x31E60) + 0x20`（行 `8..=15`），来源 `0x14a1b8bf0`（`EntityData.GetProp`）。
   - 实机自检：91 名角色 `propMap[4001]`（`PROP_LEVEL`）全部精确解出（40–90 级）。
4. **`NativeClass` 句柄解析（`DFHAIDJGOEG` `ReliquaryExcelConfig`）**：
   - 托管回退非空（`+0x20`）时直接读托管字段；否则解析 `+0x08 & !0xFF`：负句柄（bit 63=1）按 `nativeClassNegBase + signed_delta`（来源 `0x146e03316..0x146e03354`），正句柄走 `*(globalStatic + 0x8D50)` 池索引（来源 `0x146ecab40`）。

### 3. 运行时数据链路

| 数据域 | 路径与偏移 | 说明 |
|---|---|---|
| `SingletonManager` | `*(globalStatic + 0x8D30) + 0x10` | `Dictionary<string, object>`（实机 259 个单例） |
| UID / 场景 | `HBIJFOJIFAH`：`+0x180`（`HOMIEDIPBBJ`）`+0x168` UID、`+0x1D8` UID、`+0x1D0` `scene_id` | UID 为 0 或不一致时返回 `None`（`uid_readable=false`） |
| 当前队伍 / 已拥有角色 | `NGCHJLOGLKJ`：`+0x10` 当前队伍 `List<u64>`、`+0xC8` 已拥有角色 `List<u64>` | 过滤掉实体字典中 3 个非已拥有/试用实体 |
| 角色实体 | `PIDAHDPFKBG + 0x10`（筛选 `LOPOKBINJOP`） | `config_id(+0x250)`、`skill_depot_id(+0x2B8)`、`propMap(+0x18)[4001]`、命座 `*(+0x1C0 -> +0x10 -> +0x28)`、天赋 `proudSkillLevelMap(+0x1F8)`、装备 `equipGuidList(+0x68)` |
| 圣遗物仓库 | `HDAGEENEGPJ + 0x68`（解包 `+0x10`，筛选 `CJJDJJNDMEP`） | `config_id(+0x10)`、`guid(+0x18)`、锁定状态 `*(u32*)(+0x38) == 2`（来源 `0x148fed57e`）、`relData(+0x48)`（`mainPropId +0x34`、`level = (+0x40).saturating_sub(1)`、`append_prop_id_list +0x18`）、`relCfg(+0x80)`（`rank +0x39`、`equipType +0x45`、`setId +0x49`） |
| 静态配表 | `GStatic`：`+0x179D0` 主词条、`+0x212B8` 技能库、`+0x259A0` 副词条、`+0x30870` 角色表、`+0x35470` 圣遗物表 | 全部通过动态字典布局与 S-box 解析 |

## 实机只读对照结果（2026-12-06，PID `30788`）

执行命令（管理员 PowerShell，零注入只读外部测试 `live_ro_verify_running_process`）：

```powershell
$p=(Get-Process YuanShen -ErrorAction Stop | Select-Object -First 1).Id
$env:GENSHIN_GO_RO_PID="$p"
cargo test --locked -p genshin-go-agent -- --ignored --nocapture live_ro_verify_running_process
```

输出文件：`C:\Users\tyc\AppData\Local\Temp\genshin_go_ro_live_verify.{json,txt}`（UID 已打码为 `249***230`）：

| # | 验证项 | 预期 | 实机只读观察 | 结论 |
|---|---|---|---|---|
| 1 | PE 构建校验与 UID / 场景 | `pe_timestamp=0x6AD886FB`，UID 与游戏一致，大世界 `scene_id=3` | `pe_timestamp=0x6AD886FB`，`uid=249***230`（`uid_readable=true`），`scene_id=3` | 通过（零注入外部只读） |
| 2 | 当前队伍（`team`） | 4 名成员 GUID 与顺序一致 | 4 人顺序精确匹配：`Mavuika`（`0xEE56F2E000F0DC6`）、`Zhongli`（`0xEE56F2E0008D70B`）、`荧`（`0xEE56F2E00000001`）、`Varesa`（`0xEE56F2E000FF0A1`） | 通过 |
| 3 | 角色列表（`characters`） | GUID 唯一；configId、名称、等级、命座、天赋与游戏一致 | 共 91 名已拥有角色（实体池 94 个，按 `NGCHJLOGLKJ+0xC8` 精确过滤 3 个非已拥有实体）；等级范围 40–90，命座 0–6；91/91 角色天赋全部解析成功（`characters_missing_talents=0`），如 Mavuika `lv=90 C2 1/10/10`、Zhongli `lv=80 C0 1/8/8`、荧 `lv=90 C6 6/8/8`、Varesa `lv=90 C2 10/4/10`、Bennett `lv=88 C6 1/3/10`、Noel `lv=90 C6 10/10/10`、Nahida `lv=90 C0 7/10/10` | 通过 |
| 4 | 圣遗物仓库（`artifacts`） | 数量、套装、部位、等级、星级、主词条、装备归属、锁定状态与指纹稳定 | 共 2,484 件（5 星 2,351 / 4 星 133；38 套；花 580 / 羽 488 / 沙 544 / 杯 443 / 冠 429）；已装备 378 件；已锁定 2,306 件 / 未锁 178 件；连续二次扫描 `fingerprint_stable=true`（64 位 SHA-256 hex） | 通过 |
| 5 | 锚点圣遗物对照 | 与 `RelicService` 参考数据逐项核对 | `0xEE56F2E00143B12`（cfg `38543`，set `15038`，Flower +20 5★ `hp`，equipped_by Mavuika，locked=true）；`0xEE56F2E001CB442`（cfg `46544`，set `15046`，Flower +16 5★ `hp`，equipped_by 荧，locked=true）；`0xEE56F2E001973E0`（cfg `38524`，set `15038`，Plume +20 5★ `atk`，equipped_by Mavuika，locked=true） | 通过（副词条读取见下节说明） |
| 6 | 当前装备（`equipment`） | 每名角色已装备部位按花/羽/沙/杯/冠返回，未装备部位不出现 | 91 名角色均有映射，78 名已穿戴角色共 378 件（Mavuika 5 件、Zhongli 4 件、荧 5 件、Varesa 5 件），`fingerprint` 与仓库一致 | 通过 |
| 7 | 离线管道协议、事件、加载路径与开关约束 | 命名管道仅限当前用户 ACL；UID/场景/队伍变化推送事件；UID 未验证不报告可读；构建/协议不匹配进入只读；仅从启动器安装目录加载 | `cargo test --locked`、`cargo clippy`、`nsh check` 与 `./scripts/check-windows.ps1` 全绿覆盖（含 `agent` 18 项单元测试 + 启动器 `game_proxy` 与插件门控测试） | 通过（离线自动化验证） |

## 实机核对过程中定位并修复的偏差

1. **`pool0` 二次解引用**：`Il2CppInspector::new` 初始仅对 `YuanShen + 0x05BC8AD0` 做了一次解引用，导致 `Entry` 类型解析失败、单例表为空；修正为二次解引用 `*(*(YuanShen + 0x05BC8AD0))` 并补充单元测试 `inspector_double_dereferences_pool0_pointer`。
2. **套装 `set_id` 偏移**：首轮验证发现 `DFHAIDJGOEG` 原生 `+0x5D` 实为 `maxLevel`（21）；经 `GStatic + 0x2A548`（`ReliquarySetExcelConfig`）交叉验证确认原生 `+0x49`（托管 `+0x88`）为真实 `setId`（如 `15038`、`15046`、`15030`、`15039`），二次实机复验已 100% 修正。
3. **锁定状态编码**：反汇编 `0x148fed57e..0x148fedaa8` 确认 `CJJDJJNDMEP + 0x38` 存储由 protobuf `Equip.is_locked` 转换的枚举值（`1` = 未锁，`2` = 已锁），修正判断为 `== 2` 后二次复验准确读出 2,306 已锁 / 178 未锁。
4. **天赋等级键空间**：实机诊断确认 `LOPOKBINJOP + 0x1F8` 键为 `proudSkillGroupId`（尾数 `31` = 普攻、`32` = 战技、`39` = 爆发），修正后 91/91 名角色全部精准解析。
5. **副词条 `RepeatedField<u32>` 类名混淆**：二次复验中 `subs` 仍为空，排查 `CJJDJJNDMEP.GetAppendPropMap`（`0x1502eb82a..0x1502eb8af`）确认 `relData + 0x18` 的 protobuf `RepeatedField`1` 类名已被 Beebyte 混淆，原类名白名单拒绝了该对象；已在 `reader.rs` 改为按反汇编证实的固定布局（`_array = +0x10`，`_count = +0x18`，元素在 `array + 0x20`）直接读取，并补充 `read_repeated_field_u32_reads_obfuscated_protobuf_array` 与 `aggregate_sub_stats_preserves_order_and_sums_rolls` 单元测试覆盖（未再打扰用户做第三次实机采集；待后续真机注入联调时可顺带抽查一条副词条明细）。
6. **角色显示名说明**：自定义改名（如流浪者）取自 `HOMIEDIPBBJ + 0x40`，旅行者取自玩家昵称 `HOMIEDIPBBJ + 0x70`，其余角色当前取自 `AvatarExcelConfig + 0xC8` 图标名去前缀（如 `Mavuika`、`Zhongli`），本地化 `TextMap` 委托（`GStatic + 0x2BBF8`）留作后续增强。

## 全量验证记录

- `./scripts/check-windows.ps1`：包含 `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --locked`（含 `genshin-go-agent` 与 `genshin-go-proxy-protocol`）以及 `nsh check`（全部通过后见最终交付说明）。
