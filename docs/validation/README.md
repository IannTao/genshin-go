# 历史验证与评估记录（仅作历史证据）

本目录保存一次性评估报告、实测数据与各 Issue 的实机验证记录，**仅作历史证据与追溯依据，不作为 agent 规则源**，也不属于默认规则阅读路径。

- 现行协作与工程规则：[AGENTS.md](../../AGENTS.md)、[CODING_STANDARDS.md](../../CODING_STANDARDS.md)、[DESIGN.md](../../DESIGN.md)、[GLOSSARY.md](../../GLOSSARY.md)
- 架构与护栏权威文档：[docs/architecture/README.md](../architecture/README.md)、[docs/adr/](../adr/)
- 本目录历史文档的结论与路径可能已过期，发现冲突时以现行权威文档与仓库门禁为准。

## 迁入记录（Issue #350）

- [clippy-max-fn-params-bools.md](clippy-max-fn-params-bools.md)：原 `docs/agents/` 的一次性 Clippy 评估报告，结论已收敛到 `CODING_STANDARDS.md`。
- [skill-fit-ohmyrust.md](skill-fit-ohmyrust.md)：原 `docs/agents/` 的外部 skill 适配评估报告，含 `skills-lock.json` 过期陈述勘误。

## 评估记录（Issue #352）

- [no-prose-352-vendored-skills.md](no-prose-352-vendored-skills.md)：三块上游 vendored skill 文本（`rust-skills`、`nsh/references`、`design-guides.md`）的预注册盲测消融、删减决定、偏差记录与验收 checklist 保留依据。

## 评估记录（Issue #354）

- [no-prose-354-surviving-prose.md](no-prose-354-surviving-prose.md)：存活判断/操作/安全 prose 的预注册盲测消融、过程 prose 删减决定（删除 P-R 4 文档与 P-U 4 文件）、偏差与审计证据。
