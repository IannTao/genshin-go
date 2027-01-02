# 项目技能索引

本目录是 Genshin-Go 的仓库内技能索引。UI/UX 权威顺序与冲突裁决只在 [DESIGN.md](../../DESIGN.md)「权威来源与冲突仲裁」定义；各 skill 与本文只引用该节，不另立顺序或并存入口。

## UI/UX 技能

| Skill | 用途 |
| --- | --- |
| [genshin-go-ui-rules](./genshin-go-ui-rules/SKILL.md) | owner 拍板记录（米色+琥珀金、路线 B、有图必显、七元素图标、预览稿 1920×1280/公共底座、动效优先级）与规范/流程/验收指针；不复述规范数值或门禁清单 |
| [nsh-design-guides](./nsh-design-guides/SKILL.md) | NSH 0.12.0 UI 规范技能：上游 NSH 差异与指针、[motion-gate.md](./nsh-design-guides/references/motion-gate.md) 动效频率闸门、[checklists.md](./nsh-design-guides/references/checklists.md) Accessibility / Finishing / Design review 验收清单 |

## 开发与领域技能

| Skill | 用途 |
| --- | --- |
| [nsh](./nsh/SKILL.md) | TSX 界面、原生桥接与 NSH 0.12.0 CLI/测试/打包 |
| [capture-game-update](./capture-game-update/SKILL.md) | 内置抓包在客户端/服务端更新后的诊断与修复 |

## 仓库指针

- 架构文档、禁止事项、护栏清单与失败修复索引：[docs/architecture/README.md](../../docs/architecture/README.md)
- 审阅清单：[seam-review-checklist.md](../../docs/agents/seam-review-checklist.md)
- 测试分层与生产隔离：[docs/agents/testing-seams.md](../../docs/agents/testing-seams.md) 与 [ADR-0005](../../docs/adr/ADR-0005-production-test-isolation.md)
- 设计稿归档与打开方式：[docs/design/README.md](../../docs/design/README.md)
- owner 新拍板/新全站规则：先在 [genshin-go-ui-rules](./genshin-go-ui-rules/SKILL.md) 带日期记录；规范变化同步 [DESIGN.md](../../DESIGN.md) 与 `ui/design/`，归档变化同步 [docs/design/README.md](../../docs/design/README.md)。

## 上游归属与归档说明

- `rust-skills`（`leonardomso/rust-skills@0e94a9e517cb2539bfd30694f5d785f610c27374`，MIT，Copyright (c) 2025 Leonardo Maldonado）已按 #352 盲测结果移除；Rust 通用纪律以 [Cargo.toml](../../Cargo.toml) `[workspace.lints]`、Clippy 与 [CODING_STANDARDS.md](../../CODING_STANDARDS.md) 为准。
- `nsh` 上游参考（`longbridge/nsh@7b4d3a743925613d6b709ed111032741c7f49383`，MIT）与 `nsh-design-guides/references/design-guides.md`（`longbridge/nsh@b799cb02bf7b01ffec81b2d2df6b42fee56f9b74`，MIT）已按 #352 盲测结果改为 `nsh` MCP/在线文档指针；项目覆盖、`motion-gate.md` 与验收清单保留在 `.agents/skills/`。
