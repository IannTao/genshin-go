# genshin-data

启动器与离线数据生成器共享的纯数据层：强类型 Schema、版本化文档容器、运行期索引与试算规则的唯一归属地。

## 依赖边界

本 crate **零界面、零网络、零平台特定依赖**：

- 禁止依赖 `nsh-*`、`reqwest`、`hyper`、`tokio` 等 UI / 网络 / 异步运行时 crate；
- 禁止依赖 `windows`、`winapi`、`objc2`、`cocoa`、`gtk`、`glib`、`winit` 等 GUI 或操作系统专用 crate；
- 禁止声明 `[target.*]` 平台条件依赖；
- 源码不得直接使用 `std::fs`、`std::net` 或 `std::process`（`std::io` 仅用于 deflate 编解码）。

允许的依赖只服务于纯数据处理：`serde` / `serde_json` 负责序列化，`thiserror` 定义结构化错误，`sha2` 计算校验和，`flate2` 处理 raw deflate。`scripts/check-static.ps1` 会解析本 crate 的 `Cargo.toml` 与源码，一旦出现上述依赖或 API 即失败。

需要读写磁盘、访问网络或渲染界面的代码留在 `crates/core`、`crates/workbench` 或生成器中，由调用方把字节交给本 crate。

## 模块

| 模块 | 职责 |
| --- | --- |
| `container` | 游戏资料包 v3 与游戏数据表 v2 容器、raw deflate 编解码、末尾 SHA-256 校验 |
| `error` | `thiserror` 结构化错误 `DataError`，每个加载阶段一个语义变体 |
| `keys` | GOOD v3 键与内部整数 ID（扩展位） |
| `entities` | 全领域强类型实体模型（扩展位） |
| `index` | GOOD 键、内部 ID、成就阶段、材料反查与中文搜索索引（扩展位） |
| `calc` | 角色 / 武器 / 圣遗物试算与档位查询（扩展位） |

## 版本化文档

两种文档共用同一套封装与校验规则：

| 文档 | `format` | 版本 | 发布资产名 |
| --- | --- | --- | --- |
| 游戏资料包 | `genshin-go-encyclopedia` | 3 | `encyclopedia-v3.json` |
| 游戏数据表 | `genshin-go-game-data` | 2 | `game-data-v2.json` |

游戏数据表 v2 携带七张映射表：`characters`、`skills`、`weapons`、`artifacts`、`mainProps`、`subAffixes`、`materials`。

文档是紧凑 UTF-8 JSON 对象，`checksum` 永远是最后一个成员，值为「除该成员外的全部字节 + 对象结尾 `}`」的小写 SHA-256：

```json
{"format":"genshin-go-encyclopedia","version":3,"gameVersion":"7.2","sourceRevision":"...","generatedAt":"...","characters":[],"checksum":"<64 位小写十六进制>"}
```

加载顺序固定为：

1. raw deflate 解压（`GamePack::from_deflated_bytes`）；
2. 解析 JSON 并校验 `format` / `version`（缺失字段、未知格式、版本不符分别报错）；
3. 重算末尾 SHA-256 并与文档记录比较。

序列化使用 `to_bytes` / `to_deflated_bytes`，解析使用 `from_bytes` / `from_deflated_bytes`，两者都返回 `Result<_, DataError>`。

## 错误模型

`DataError` 全部变体均为具体类型，可被上层 `match`，不使用 `Box<dyn Error>`：

- `InvalidDeflate` / `Compression`：raw deflate 坏流或压缩失败；
- `InvalidJson` / `MissingField`：解析失败与必填字段缺失；
- `MissingChecksum` / `MalformedChecksum` / `ChecksumMismatch`：末尾校验和的缺失、格式与失配；
- `FormatMismatch` / `UnsupportedVersion`：文档格式或版本不符；
- `UnknownEnumValue`：封闭枚举收到未知值，不静默回退默认值；
- `DocumentTooLarge`：文档超过 32 MiB 上限。

## 验证

```powershell
cargo check -p genshin-data
cargo clippy -p genshin-data --all-targets -- -D warnings
cargo test -p genshin-data
```

单元测试覆盖两种容器的明文与 raw deflate 往返，以及版本不符、SHA 失配、坏 deflate、缺必填字段、格式不符、未知格式、checksum 缺失或格式错误等失败分支；全部使用内存数据，不读磁盘或用户目录。
