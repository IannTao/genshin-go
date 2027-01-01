# 项目技能索引

本目录是 Genshin-Go 的仓库内技能索引。UI/UX 权威顺序与冲突裁决只在 [DESIGN.md](../../DESIGN.md)「权威来源与冲突仲裁」定义；各 skill 与本文只引用该节，不另立顺序或并存入口。

## UI/UX 技能

| Skill | 用途 |
| --- | --- |
| [ui-design-workflow](./ui-design-workflow/SKILL.md) | **单一设计流程入口**：只读诊断与方向探索 → 高保真 HTML 预览 → 实装真实截图审计 → 独立评审 → 定稿交接与验收。按需子阶段参考：[html-preview.md](./ui-design-workflow/references/html-preview.md)（公共底座/审阅工具/打包/归档）、[handoff-acceptance.md](./ui-design-workflow/references/handoff-acceptance.md)（交接与实装截图验收）、[oil-ui-adoption.md](./ui-design-workflow/references/oil-ui-adoption.md)（来源与规则取舍） |
| [genshin-go-ui-rules](./genshin-go-ui-rules/SKILL.md) | owner 拍板记录（米色+琥珀金、路线 B、有图必显、七元素图标、预览稿 1920×1280/公共底座、动效优先级）与规范/流程/验收指针；不复述规范数值或门禁清单 |
| [nsh-design-guides](./nsh-design-guides/SKILL.md) | NSH 0.12.0 UI 规范技能：上游 NSH 差异与指针、[motion-gate.md](./nsh-design-guides/references/motion-gate.md) 动效频率闸门、Accessibility / Finishing / Design review 验收清单；上游 `references/design-guides.md` 仅作规范参考（评估见后续票） |

## 开发与领域技能

| Skill | 用途 |
| --- | --- |
| [nsh](./nsh/SKILL.md) | TSX 界面、原生桥接与 NSH 0.12.0 CLI/测试/打包 |
| [rust-skills](./rust-skills/SKILL.md) | Rust 编写/评审规则（上游 MIT，保留 `LICENSE` 与归属） |
| [capture-game-update](./capture-game-update/SKILL.md) | 内置抓包在客户端/服务端更新后的诊断与修复 |

## 仓库指针

- 架构文档、禁止事项、护栏清单与失败修复索引：[docs/architecture/README.md](../../docs/architecture/README.md)
- 审阅清单：[docs/agents/reviewer-checklist.md](../../docs/agents/reviewer-checklist.md) 与 [seam-review-checklist.md](../../docs/agents/seam-review-checklist.md)；worker spec：[worker-spec-template.md](../../docs/agents/worker-spec-template.md)
- 测试分层与生产隔离：[docs/agents/testing-seams.md](../../docs/agents/testing-seams.md) 与 [ADR-0005](../../docs/adr/ADR-0005-production-test-isolation.md)
- 设计稿归档与打开方式：[docs/design/README.md](../../docs/design/README.md)
- 公共底座、打包器或仓库预览流程变化：更新 [ui-design-workflow 的预览参考](./ui-design-workflow/references/html-preview.md) 并以 `docs/design/sample-home.html` 为活样板复核。
- owner 新拍板/新全站规则：先在 [genshin-go-ui-rules](./genshin-go-ui-rules/SKILL.md) 带日期记录；规范变化同步 [DESIGN.md](../../DESIGN.md) 与 `ui/design/`，流程变化同步 [ui-design-workflow](./ui-design-workflow/SKILL.md)，归档变化同步 [docs/design/README.md](../../docs/design/README.md)。
