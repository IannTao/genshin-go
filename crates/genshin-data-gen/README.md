# genshin-data-gen

离线生成、打包与校验**游戏数据仓库**的独立 crate。它复用 [`genshin-data`](../genshin-data/README.md) 的强类型 Schema 与版本化容器，但**不属于桌面启动器可执行文件的依赖图**：`apps/desktop` 与 `crates/workbench` 不得依赖它，`scripts/check-static.ps1` 用 `cargo tree` 与清单扫描兜底。

## 命令

```powershell
cargo run -p genshin-data-gen -- build `
    --anime-game-data <AnimeGameData 检出目录> `
    --snap-metadata <Snap.Metadata 检出目录> `
    --genshin-db <genshin-db 检出目录> `
    --output <输出目录> `
    --game-version 7.2 `
    [--observation-snapshot <观测枢快照>] `
    [--generated-at 2026-01-01T00:00:00Z] `
    [--overwrite]

cargo run -p genshin-data-gen -- pack `
    --repository <数据仓库目录> `
    [--output dist] [--overwrite]

cargo run -p genshin-data-gen -- verify `
    [--repository <数据仓库目录>] `
    [--dist dist] [--release-minimums]

# 仅数据维护者使用；桌面运行期绝不调用
cargo run -p genshin-data-gen -- fetch `
    --anime-game-data <目录> --snap-metadata <目录> --genshin-db <目录> `
    --observation-output <快照文件> [--retries 3] [--skip-git] [--skip-observation]
```

`build`、`pack` 与 `verify` 完全离线：只读本地文件，不访问网络，不读写 `%LOCALAPPDATA%`，测试输出写到系统临时目录。`verify` 至少需要 `--repository` 或 `--dist` 之一；只给 `--dist` 时直接校验收到的四个发布资产。`fetch` 是唯一联网命令，用于同步三大上游 Git 仓库并缓存观测枢 `channel_id=189` 快照。

## 输入

- `AnimeGameData`：`ExcelBinOutput/*.json` 与 `TextMap/TextMap_MediumCHS.json`、`TextMap_MediumEN.json`（与 Excel 哈希对齐）；同时合并 `TextMapCHS.json`、`TextMapEN.json` 作为回退。
- `Snap.Metadata`：`Genshin/CHS/*.json` 与 `Genshin/CHS/Avatar/*.json`；`Genshin/EN` 提供角色、武器与圣遗物套装的英文名。
- `genshin-db`：`src/data/ChineseSimplified`、`src/data/English`、`src/data/stats`、`src/data/version`。
- 观测枢快照（可选）：`channel_id=189` 静态列表的扁平 JSON；提供秘境、敌人、材料、食物、成就合辑图标，并作为角色/武器/圣遗物缺图兜底。

所有写入的 `iconUrl` 必须是 HTTPS 且位于 `mihoyo.com`、`hoyoverse.com`、`hoyolab.com`、`yuanshen.com` 或其子域；第三方域名会让 `build` 以非零码失败。

## 输出

- 数据仓库：`core/`、`locales/zh-CN/`、`reports/` 与逐文件 SHA-256 的 `manifest.json`；存在快照时 manifest 额外记录 `observation.fetchedAt` 与 `observation.sha256`。
- 客户端产物：`dist/encyclopedia-v3.json`、`dist/encyclopedia-v3.json.deflate`、`dist/game-data-v2.json`、`dist/game-data-v2.json.deflate`，全部复用 `genshin-data::container` 的紧凑 JSON、末尾 SHA-256 与 raw deflate 布局。

完整字段范围、融合规则、图标白名单、打包与校验门禁见 [docs/genshin-data-repository.md](../../docs/genshin-data-repository.md)。

## 模块

| 模块 | 职责 |
| --- | --- |
| `input` | 读取三源目录、记录来源与修订号、抽取来源中立字段 |
| `observation` | 读取并校验离线观测枢快照与官方图链白名单 |
| `merge` | 按 `AnimeGameData > Snap.Metadata > genshin-db` 合并并生成冲突报告 |
| `derive` | GOOD v3 键派生、官方变体例外表、材料 ID 后缀登记表与同域碰撞 fail-closed |
| `convert` | 强类型实体、成长表、抓包映射、图标补齐、未发布/占位行排除与覆盖率报告 |
| `repository` | 分目录写出、manifest SHA-256 与离线校验 |
| `pack` | 裁剪并封装两套版本化产物，校验 deflate 往返、强类型与最低条目数 |
| `fetch` | 数据维护者专用的上游同步与快照缓存，不进入桌面依赖图 |
| `main` | 手写极简参数解析，不引入 CLI 框架 |

## 测试

```powershell
cargo test -p genshin-data-gen
cargo clippy -p genshin-data-gen --all-targets -- -D warnings
```

仓库内夹具在 `tests/data/{anime,snap,genshin-db,observation}`，覆盖 `build → pack → verify`、五类图标补齐、第三方域名拒绝、冲突裁决、键碰撞、缺字段告警、二次构建/打包零 diff 与哈希篡改失败；`tests/build.rs` 另有未命名材料正/反例、`KeySigil` 正例与未登记材料同名碰撞反例。

真实上游全量构建用例默认 `#[ignore]`，在本机检出三源后执行（7.2 上游 `build → verify` 与 `pack → verify --release-minimums` 已实测通过）：

```powershell
$env:GENSHIN_DATA_GEN_ANIME_GAME_DATA = 'D:\checkouts\AnimeGameData'
$env:GENSHIN_DATA_GEN_SNAP_METADATA = 'D:\checkouts\Snap.Metadata'
$env:GENSHIN_DATA_GEN_GENSHIN_DB = 'D:\checkouts\genshin-db'
$env:GENSHIN_DATA_GEN_OBSERVATION_SNAPSHOT = 'D:\checkouts\observation.json' # 可选
cargo test -p genshin-data-gen --test build real_upstream_build -- --ignored
```

内存基线 harness 只依赖 `genshin-data` 且不启动 UI：

```powershell
cargo run --release -p genshin-data-gen --example pack_memory -- dist/encyclopedia-v3.json
```
