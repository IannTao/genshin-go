# genshin-data-gen

离线生成与校验**游戏数据仓库**的独立 crate。它复用 [`genshin-data`](../genshin-data/README.md) 的强类型 Schema，但**不属于桌面启动器可执行文件的依赖图**：`apps/desktop` 与 `crates/workbench` 不得依赖它，`scripts/check-static.ps1` 用 `cargo tree` 与清单扫描兜底。

## 命令

```powershell
cargo run -p genshin-data-gen -- build `
    --anime-game-data <AnimeGameData 检出目录> `
    --snap-metadata <Snap.Metadata 检出目录> `
    --genshin-db <genshin-db 检出目录> `
    --output <输出目录> `
    --game-version 7.2 `
    [--generated-at 2026-01-01T00:00:00Z] `
    [--overwrite]

cargo run -p genshin-data-gen -- verify --repository <数据仓库目录>
```

`build` 与 `verify` 完全离线：只读三个本地目录，不访问网络，不读写 `%LOCALAPPDATA%`，测试输出写到系统临时目录。

## 输入

- `AnimeGameData`：`ExcelBinOutput/*.json` 与 `TextMap/TextMapCHS.json`、`TextMap/TextMapEN.json`。
- `Snap.Metadata`：`Genshin/CHS/*.json` 与 `Genshin/CHS/Avatar/*.json`，可选 `Genshin/EN` 英文名。
- `genshin-db`：`src/data/ChineseSimplified`、`src/data/English`、`src/data/stats`、`src/data/version`。

完整字段范围、融合规则、输出结构与确定性说明见 [docs/genshin-data-repository.md](../../docs/genshin-data-repository.md)。

## 模块

| 模块 | 职责 |
| --- | --- |
| `input` | 读取三源目录、记录来源与修订号、抽取来源中立字段 |
| `merge` | 按 `AnimeGameData > Snap.Metadata > genshin-db` 合并并生成冲突报告 |
| `derive` | GOOD v3 键派生、极小例外表与同域碰撞 fail-closed |
| `convert` | 强类型实体、成长表、抓包映射与覆盖率报告 |
| `repository` | 分目录写出、manifest SHA-256 与离线校验 |
| `main` | 手写极简参数解析，不引入 CLI 框架 |

## 测试

```powershell
cargo test -p genshin-data-gen
cargo clippy -p genshin-data-gen --all-targets -- -D warnings
```

仓库内夹具在 `tests/data/{anime,snap,genshin-db}`，覆盖 `build → verify`、冲突裁决、键碰撞、缺字段告警、二次构建零 diff 与哈希篡改失败。

真实上游全量构建用例默认 `#[ignore]`，在本机检出三源后执行：

```powershell
$env:GENSHIN_DATA_GEN_ANIME_GAME_DATA = 'D:\checkouts\AnimeGameData'
$env:GENSHIN_DATA_GEN_SNAP_METADATA = 'D:\checkouts\Snap.Metadata'
$env:GENSHIN_DATA_GEN_GENSHIN_DB = 'D:\checkouts\genshin-db'
cargo test -p genshin-data-gen --test build real_upstream_build -- --ignored
```
