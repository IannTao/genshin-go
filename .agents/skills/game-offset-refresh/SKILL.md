---
name: game-offset-refresh
description: 游戏客户端更新后重新定位 Genshin-Go 代理的只读内存偏移表（单例、模块链、解码表、圣遗物锚点）并同步 crates/agent/src/live 与构建允许列表。当客户端版本或 PE 时间戳变化、握手构建校验失败、live 测试报「玩家模块尚未初始化」或既有偏移失效时使用。
---

# 游戏更新后的代理偏移刷新

面向新 agent 的独立操作手册：按本文从头执行，不需要本次会话或 #84 的上下文。只沉淀只读流程与脚本，不改代理读取语义、不碰 #85/#86 范围。

## 边界与原则

- **只读**：只允许 `OpenProcess(PROCESS_VM_READ | PROCESS_QUERY_INFORMATION)` 与 `ReadProcessMemory`。禁止 `WriteProcessMemory`、远程线程、DLL 注入、调试附加、修改游戏文件或账号状态。
- **不联网**：不抓包、不请求服务器、不上传快照；参考数据只读本机已有导出。
- **失败关闭**：偏移没验证通过时保持代理只读，绝不以旧偏移强读或伪造数据。
- **只改偏移与允许列表**：读取语义、协议编解码、UI 行为不在本技能范围；产品行为变更走 [genshin-go-workflow](../genshin-go-workflow/SKILL.md)。
- **产物位置**：探针脚本与 profile 在 `scripts/`，验证记录在 `docs/validation/issue-<编号>.md`，Rust 偏移在 [crates/agent/src/live/schema.rs](../../../crates/agent/src/live/schema.rs)。

## 触发条件

出现任一项即按本技能处理：

- 客户端 `game_version` 或 `YuanShen.exe` 的 PE `TimeDateStamp` 变化；启动器握手返回构建不支持。
- agent 返回 `SourceError::UnsupportedBuild`，或 live 测试报 `PE=0x...（仅支持国服 ...）`。
- live 测试报「玩家模块尚未初始化」「队伍模块尚未初始化」「无法解析 SingletonManager 字典布局」「配表解码表尚未就绪」「SafeUInt32 解码表尚未就绪」。
- 实机快照角色数、圣遗物数或 UID 明显异常，且已排除未登录/加载中。
- 需要为新版本补 `SUPPORTED_GAME_BUILDS` 或 `PINNED_PE_TIMESTAMP`。

## 前置条件

- Windows x64、PowerShell 7.2+、管理员 PowerShell（只读打开游戏进程需要）。
- 国服官服原神已启动并登录到大世界；加载界面或登录界面读不到玩家模块是正常现象。
- 仓库依赖已安装，`cargo`、`nsh` 可用；`nsh` 通常在 `%LOCALAPPDATA%\nsh\bin`。
- 本机若有 GGScanner GOOD 导出或 RelicService 数据，仅作为抽样参考；不得联网获取。
- 开工前先跑 `git status --porcelain`，非本人改动先确认归属，不覆盖。

## 固定交付物

| 产物 | 用途 |
|---|---|
| [scripts/probe-game-offsets.ps1](../../../scripts/probe-game-offsets.ps1) | 参数化只读探针：PE、RVA、单例、模块链、解码表、锚点、副词条 |
| [scripts/game-offsets.profile.json](../../../scripts/game-offsets.profile.json) | 版本、PE、RVA、全局偏移、IL2CPP 布局、锚点配置 |
| [scripts/verify-game-live.ps1](../../../scripts/verify-game-live.ps1) | 管理员下运行 `live_ro_verify_running_process` 的包装脚本 |
| `docs/validation/issue-<编号>.md` | 本次演练/升级的实机记录与结论 |

## 1. 建立现场基线

1. 记录当前分支、提交与工作区状态：`git status --porcelain`、`git log --oneline -3`。
2. 读客户端版本：`C:\Program Files\Genshin Impact\Genshin Impact Game\config.ini` 的 `[General] game_version`。
3. 静态读 PE 时间戳（不需要打开游戏进程）：

   ```powershell
   $exe = 'C:\Program Files\Genshin Impact\Genshin Impact Game\YuanShen.exe'
   $fs = [IO.File]::OpenRead($exe)
   try {
       $br = [IO.BinaryReader]::new($fs)
       $fs.Position = 0x3C
       $peOffset = $br.ReadUInt32()
       $fs.Position = $peOffset + 8
       'PE TimeDateStamp = 0x{0:X8}' -f $br.ReadUInt32()
   } finally { $fs.Dispose() }
   ```

4. 对照三处版本钉死值：`crates/proxy-protocol/src/lib.rs` 的 `SUPPORTED_GAME_BUILDS`、`crates/agent/src/live/schema.rs` 的 `PINNED_GAME_BUILD` 与 `PINNED_PE_TIMESTAMP`、profile 的 `version` 与 `peTimestamp`。
5. 若版本未变但 PE 变了，按热更新处理：仍要重新核验 RVA 与偏移，不能只改版本字符串。

## 2. 跑只读探针

管理员 PowerShell：

```powershell
cd <仓库根目录>
pwsh -NoProfile -File .\scripts\probe-game-offsets.ps1
```

默认输出 `%TEMP%\genshin_go_offsets_probe.json`，同时在控制台打印每项检查。退出码：`0` 全部关键项通过；`1` 有失败项；`3` 未找到游戏进程；`4` 打开进程被拒绝（通常不是管理员）。失败时先保留报告，不要连跑多次。

常用参数：

| 参数 | 用途 |
|---|---|
| `-ProfilePath <json>` | 换用新版本的偏移与锚点 profile |
| `-ProcessId <pid>` / `-ProcessName <name>` | 指定进程；默认按 `YuanShen` 查找 |
| `-ModuleBase 0x...` | 直接指定 `YuanShen.exe` 基址，仍用 PID 打开进程 |
| `-GameVersion <ver>` / `-ExpectedPeTimestamp 0x...` | 覆盖报告与 PE 期望值 |
| `-OutputPath <path>` | 指定报告路径 |
| `-SkipPeCheck` | 只记录 PE，不因不一致判失败（收集新版本现场时用） |
| `-AllowFailures` | 有失败项也以 0 退出，便于批量收集 |
| `-SelfTest` | 不打开游戏，用合成表验证脚本自带的 S-box / SafeUInt32 / SafeDouble / NativeClass 解码实现 |

新版本首次探测建议：

```powershell
Copy-Item .\scripts\game-offsets.profile.json .\scripts\game-offsets.<新版本>.json
pwsh -NoProfile -File .\scripts\probe-game-offsets.ps1 `
  -ProfilePath .\scripts\game-offsets.<新版本>.json `
  -GameVersion <新版本> -ExpectedPeTimestamp 0x<新PE> -SkipPeCheck -AllowFailures
```

先看 `checks` 与 `result` 的 `globalStatic`、`poolBase`、`singletonCount`、`modules`、`avatarCount`、`artifactCount`、`anchors`，再逐项替换 profile 里的 RVA/偏移。

## 3. 解析 IL2CPP 元数据与单例

探针内部按以下链路读取，失败时按同样顺序排查：

1. **`pool0` 二次解引用**：`pool_first = *(YuanShen + rvAs.pool0)`，`pool_base = *pool_first`。只解一次会让 `Il2CppClass` 地址落在错误位置，表现为字典布局解析失败、单例表为空。
2. **`globalStatic`**：`*(YuanShen + rvAs.globalStatic)`；未登录/加载中可能为 0。`globalStatic + 0x8D30` 是 `SingletonManager` 根对象，`+0x10` 是 `Dictionary<string, object>`。
3. **动态解析泛型容器**：`Dictionary<K,V>` 与 `List<T>` 的 `entries` / `count` / `_items` / `_size` 偏移在 7.2.0 按实例随机化。必须从 `Il2CppClass` 字段描述符读取字段名与偏移，不能写死；entry 类的 `hashCode` / `key` / `value` 还要减去对象头 `0x10`。
4. **遍历字典**：跳过 `hashCode < 0` 的空槽；用 class name 过滤实体（`LOPOKBINJOP`）与圣遗物（`CJJDJJNDMEP`）。`_singletons` 的 key 是 `System.String`，读取时按 `+0x10` 长度、`+0x14` UTF-16 载荷。
5. **模块链**：从单例表取 `HBIJFOJIFAH`（玩家）、`NGCHJLOGLKJ`（队伍）、`PIDAHDPFKBG`（实体）、`HDAGEENEGPJ`（物品）。报告里的 `singletonNames` 可用于对比混淆类名是否变化。
6. **类名变化时**：先用报告中的完整单例名列表，结合字段偏移与数据特征（UID、场景、GUID 字典、圣遗物锁定位）确定新类名，再更新 profile 与 `schema.rs` 的 `SINGLETON_*` / `CLASS_*`。不要按名字猜；用 `probe` 的角色数、物品数、锚点结果反证。

## 4. 校验解码算法

探针用已知锚点自检，全部通过才继续改 Rust：

- **S-box（`COJIPHBKKGB` u32 / `EBGBPCMHIGK` f32）**：`ReliquaryAffixExcelConfig[501201]` 应为 `propType=20, value≈0.0272`，`[501221]` 应为 `propType=22, value≈0.0544`；技能库 `energySkill` 也应解出非零值。表在 `globalStatic + 0xE970`，XOR 密钥在 `YuanShen + 0x05872D30`。
- **`SafeUInt32`（`AEGLMBIBKNP`，16 字节带校验和）**：角色 `config_id` 与 `skill_depot_id` 必须全部通过校验和；锚点 configId 应包含 `10000007`、`10000030`、`10000106`，depot 应包含 `702`、`3001`、`10601`。表在 `globalStatic + 0xBED0`。
- **`SafeDouble`（`PDJIPANHEGJ`，16 字节带校验和）**：`propMap[4001]` 的等级应全部落在 1..120；表在 `globalStatic + 0x31E60`。
- **`NativeClass`**：圣遗物套装 `setId`、部位 `equipType`、星级 `rank` 先看 `cfg + 0x20` 托管回退；为空时解析 `raw_handle & !0xFF`，负句柄走 `nativeClassNegBase`，正句柄走 `globalStatic + 0x8D50` 池索引。

锚点不匹配时优先怀疑表偏移或解码表，而不是怀疑账号数据；账号只在确认偏移正确后才作为变量。

## 5. 用参考数据抽样核对

探针默认核对 3 件历史锚点圣遗物：GUID、configId、setId、部位、等级、星级、主词条、锁定与副词条。副词条来自 2026-11-22 GGScanner 导出，标为 `advisory`：期间强化或换装会造成正常差异，不能据此判失败。

补强核对顺序：

1. **内部一致性**：GUID 唯一；`config_id` 命中 `assets/game-data.json`；花主词条恒 `hp`、羽恒 `atk`；装备列表与 `equipped_by` 双向一致；单角色单部位不重复。
2. **参考导出**：本机 GGScanner GOOD v3 JSON 或 RelicService 导出，按「套装/部位/星级/主词条/等级/锁定」六元组比对；GOOD v3 不含实例 GUID，不能做 GUID 级对照。
3. **抽样走查**：至少 3 件锚点 + 当前队伍 4 人 + 1 名角色的装备与天赋。角色天赋键是 `proudSkillGroupId`，尾数 `31` 普攻、`32` 战技、`39` 爆发。
4. **记录差异**：只记录可解释差异（期间强化、换装、正常获取/消耗）；不能解释的差异先停下查偏移。

## 6. 同步 Rust 偏移与允许列表

profile 与 [crates/agent/src/live/schema.rs](../../../crates/agent/src/live/schema.rs) 的对应关系：

| profile | `schema.rs` 常量 |
|---|---|
| `rvAs.globalStatic` / `nativeNegBase` / `sboxXorKey` / `pool0` | `RVA_GLOBAL_STATIC` / `RVA_NATIVE_NEG_BASE` / `RVA_SBOX_XOR_KEY` / `RVA_POOL0` |
| `globalStaticOffsets.*` | `GSTATIC_*` |
| `il2cpp.*` | `KLASS_*` / `TYPEDEF_*` / `FIELD_*` |
| `singletons.*` | `SINGLETON_*` 与 `SINGLETON_MGR_DICT_OFF` |
| `playerModule` / `teamModule` / `entityModule` / `itemModule` | `PLAYER_*` / `TEAM_*` / `ENTITY_*` / `ITEM_*` |
| `avatarFields` / `reliquaryFields` / `reliquaryDataFields` / `reliquaryCfgFields` | `AVATAR_*` / `RELIQUARY_*` / `REL_DATA_*` / `REL_CFG_*` |
| `mainPropExcelFields` / `affixExcelFields` / `skillDepotFields` | `MAIN_PROP_*` / `AFFIX_*` / `SKILL_DEPOT_*` |
| `anchors` | live 测试锚点与人工抽样，不写入产品常量 |

同时更新：

- `crates/agent/src/live/schema.rs`：`PINNED_GAME_BUILD`、`PINNED_PE_TIMESTAMP`。
- `crates/proxy-protocol/src/lib.rs`：`SUPPORTED_GAME_BUILDS`（握手允许列表）。
- 若字段偏移变化，补/改 `schema.rs` 的单元测试断言；不要只改常量。
- 只改偏移与类名；读取顺序、失败关闭、事件语义保持不变。需要改行为时另开 issue。

## 7. 跑 live 验证

管理员 PowerShell，游戏在运行且已登录大世界：

```powershell
pwsh -NoProfile -File .\scripts\verify-game-live.ps1
```

等价原始命令：

```powershell
$p = (Get-Process YuanShen -ErrorAction Stop | Select-Object -First 1).Id
$env:GENSHIN_GO_RO_PID = "$p"
cargo test --locked -p genshin-go-agent -- --ignored --nocapture live_ro_verify_running_process
```

通过标准：测试退出码 0；`%TEMP%\genshin_go_ro_live_verify.{json,txt}` 中 `pe_timestamp` 正确、`uid_readable=true`、队伍与角色数非零、圣遗物数非零、`fingerprint_stable=true`，3 件锚点全部找到。随后再跑：

```powershell
cargo test --locked -p genshin-go-agent
./scripts/check-windows.ps1
```

`check-windows.ps1` 必须全绿（格式、零宽字符、文档链接、Clippy、Rust/NSH 测试）。编译久时放后台并轮询日志，不要反复重启。

## 8. 写验证记录

新建 `docs/validation/issue-<编号>.md`，至少包含：

- 验证日期、客户端版本、PE 时间戳、PID、账号状态（已登录大世界）、验证人/agent。
- 执行命令与输出文件路径。
- 探针结果表：PE、globalStatic、pool0、单例数、四模块、UID/场景、队伍/角色数、物品/圣遗物数、解码自检、TextMap。
- 锚点表：GUID、configId、setId、部位、等级、星级、主词条、副词条、锁定、结论。
- 与参考导出/本地备份的差异及解释。
- 只读零注入声明。
- `check-windows.ps1` 与 live 测试的通过记录；未验证项明确标出，不写成已通过。

## 常见坑（本轮真实踩过）

| 坑 | 正确做法 |
|---|---|
| `pool0` 只解一次 | 必须二次解引用 `*(*(YuanShen + 0x05BC8AD0))` |
| `Dictionary` / `List` 泛型实例 entries 偏移随机化 | 按 `Il2CppClass` 字段描述符动态解析并缓存；entry 字段偏移减 `0x10` 对象头 |
| 跨 4 KiB 页边界读取字符串/数组失败 | 按页剩余长度分块读，不要一次读越界；C 字符串按页推进 |
| 副词条为空 | 副词条是 Protobuf `RepeatedField<u32>`：`_array=+0x10`、`_count=+0x18`、元素在 `array+0x20`，不要按类名白名单过滤 |
| 锁定状态读反 | `CJJDJJNDMEP + 0x38` 是枚举：`1=未锁`、`2=已锁`，判断 `== 2` |
| 天赋等级对不上 | `LOPOKBINJOP + 0x1F8` 的键是 `proudSkillGroupId`，尾数 `31/32/39` 分别是普攻/战技/爆发 |
| TextMap 找不到 | TextMap 委托在 `globalStatic + 0x2BBF8`，不在 `SingletonManager` 里 |
| PowerShell here-string 吃掉反引号 | 传多行文本/正则时用单引号 here-string `@' ... '@`；双引号会插值并把反引号当转义 |
| 字典遍历出现空值 | 跳过 `hashCode < 0` 的空槽；`count` 还要与数组长度取最小值 |
| 圣遗物等级差 1 | `relData + 0x40` 存的是 `level + 1`，读取后 `saturating_sub(1)` |
| 套装 ID 取成 maxLevel | 原生 `+0x5D` 不是 setId；7.2.0 用原生 `+0x49`（托管 `+0x88`），并用套装表交叉验证 |

## 失败诊断

| 现象 / 报错 | 可能原因 | 下一步 |
|---|---|---|
| 探针退出码 4，`OpenProcess` 错误 5 | 不是管理员，或游戏以更高权限运行 | 用管理员 PowerShell 重跑；确认同为 x64；必要时把游戏和终端都退出重开 |
| 退出码 3，未找到进程 | 游戏未启动或进程名不是 `YuanShen` | 启动国服客户端并登录；用 `-ProcessName` 指定 |
| `PE TimeDateStamp` 不匹配 | 客户端更新 / 热更新 | 更新 profile 与 `PINNED_PE_TIMESTAMP`；再逐项核验 RVA |
| `globalStatic` 不可读 | 还在加载界面、未登录，或 RVA 失效 | 进入大世界重跑；仍失败则重新定位 `RVA_GLOBAL_STATIC` |
| `pool0 二次解引用` 失败 | 只解一次、RVA 失效或池未初始化 | 检查 `rvAs.pool0`；确认二次解引用；登录后再试 |
| `SingletonManager 字典布局` 失败 | `pool0` 错、`Il2CppClass` 字段偏移变、字典实例布局变 | 先修 `pool0`；再核对 `klassTypedef/fields/name`、字段名 XOR、count/offset 加法 |
| `玩家模块尚未初始化` | 未登录/加载中，或 `HBIJFOJIFAH` 类名/偏移变 | 进大世界重跑；对比 `singletonNames` 与玩家模块字段（UID/场景）找新类名 |
| 队伍/角色数为 0 | 未登录、模块类名变、List 布局变 | 确认大世界；检查 `NGCHJLOGLKJ` 与 `List<T>` 动态布局 |
| `SafeUInt32` 校验失败 | 表偏移变、解码表未就绪、字段偏移错 | 核对 `globalStatic + 0xBED0` 与 16×256 表；确认读取的是 16 字节结构 |
| S-box 锚点值不对 | 表偏移/XOR 密钥变、f32 当 u32 读 | 核对 `+0xE970`、`+0x05872D30`；用 501201/501221 反查 |
| 锚点 GUID 未找到 | 账号不同、装备已分解/转移、物品字典偏移变 | 换当前账号已知 GUID；核对 `HDAGEENEGPJ + 0x68` 与包装层 `+0x10` |
| 副词条为空或数量不对 | `RepeatedField` 布局变、`append_prop_id_list` 偏移变 | 检查 `relData + 0x18`、`_array/+0x10`、`_count/+0x18`、元素 `+0x20` |
| TextMap 为空 | 读成单例、全局偏移变 | 改读 `globalStatic + 0x2BBF8`；确认是委托对象 |
| `ReadProcessMemory` 返回部分读取 | 跨页或地址无效 | 按 4 KiB 分块；先用 `Test-PlausiblePointer` 过滤 |
| agent 返回 `UnsupportedBuild` | 允许列表/PE 未同步 | 同步 `SUPPORTED_GAME_BUILDS` 与 `PINNED_PE_TIMESTAMP` 后重跑 |

## 让老板配合（固定话术）

需要管理员权限但当前会话不是管理员时，直接发这段话，不要自行提权或反复弹 UAC：

> 老板，需要你在**管理员 PowerShell**里跑几条只读命令，用来重新确认当前客户端的内存偏移。它们只用只读权限打开游戏进程、读取内存，不注入、不写入、不联网，也不会改游戏文件或账号数据。请保持游戏已登录并停在大世界，然后依次执行：
>
> 1. `cd <仓库根目录>`
> 2. `Get-Process YuanShen | Select-Object Id, StartTime`
> 3. `pwsh -NoProfile -File .\scripts\probe-game-offsets.ps1`
> 4. `pwsh -NoProfile -File .\scripts\verify-game-live.ps1`
>
> 如果 UAC 弹窗请点“是”。跑完把控制台最后几行和 `%TEMP%\genshin_go_offsets_probe.json`、`%TEMP%\genshin_go_ro_live_verify.json` 发我。若提示找不到进程，先启动国服原神并登录到大世界再重跑。如果第 3 步报 `OpenProcess` 错误 5，请确认这个 PowerShell 窗口确实是“以管理员身份运行”。

命令模板统一用仓库内脚本，避免手抄长命令；老板只需复制四行。

## 收尾检查

- [ ] profile、`schema.rs`、`SUPPORTED_GAME_BUILDS` 三处版本/PE 一致。
- [ ] 探针关键项全绿，锚点与解码自检通过；副词条差异有解释。
- [ ] live 测试通过，快照 JSON/TXT 已留存。
- [ ] `./scripts/check-windows.ps1` 全绿。
- [ ] `docs/validation/issue-<编号>.md` 已写，未验证项明确标注。
- [ ] 只改偏移/允许列表/文档/脚本，未改读取语义或 #85/#86 范围。
- [ ] 合并 `main`、推送 remote，按 [docs/agents/issue-tracker.md](../../../docs/agents/issue-tracker.md) 回写 issue 验收项与交付评论。
