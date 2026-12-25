# artifact-engine

圣遗物分析、配装目标与资源规划的纯 Rust 计算底座，供 `genshin-go-core` 与后续桌面桥接层复用。

## 依赖边界

本 crate 只做确定性计算，零界面、零数据库、零网络、零平台依赖：

- 允许的直接依赖仅限 `genshin-data`、`serde`、`serde_json`、`thiserror`；
- 禁止依赖 `nsh-*`、`genshin-go-core`、`rusqlite` 或任何操作系统 / 平台 crate；
- 禁止声明 `[target.*]` 条件依赖，源码不得使用 `std::fs`、`std::net`、`std::process`。

`scripts/check-static.ps1` 会检查本 crate 的依赖清单、源码 API 与 `cargo tree` 运行时依赖图。

## 模块

| 模块 | 职责 |
| --- | --- |
| `model` | 不可变圣遗物输入模型、内容哈希身份、3/4 初始词条与强化次数推导；无 `rolls` 的外部快照回退到保守范围 |
| `builds` | 角色配装目标：套装约束（4 件套 / 2+2 / 散件）、部位主词条权重、副词条 0–100 权重、暴击率上限、充能下限与优先级 |
| `templates` | 内置常用角色配装模板与按元素 / 定位的回退模板，通过已加载角色与套装目录校验；全部允许用户覆盖 |
| `scoring` | 消费 `genshin-data` 的 5★/4★ 主副词条档位，输出加权有效词条数与 0–100 归一化分 |
| `config` | 场景借装策略、整理保护设置与霜尘规划状态的强类型配置载荷 |

后续阶段在现有接口上扩展：`#289` 增加 `triage` 与 `builds::filters`，`#290` 增加 `optimizer` 与 `evaluation`，`#292` 增加 `enhance`，`#293` 增加 `resource`。

## 评分口径

模型数值采用 GOOD 展示单位：百分比词条以百分点表示（`3.9` 即 `3.9%`），固定值保持原值。`scoring` 把 `genshin-data` 中以小数存储的百分比档位乘以 100 后再计算。

1. **加权有效词条数 `weighted_rolls`**：每条副词条强化（或无 `rolls` 时的聚合 `value`）先按该星级满档折算为该星级词条数，再按该星级与 5★ 满档比例折算为 5★ 等效词条（等价于除以 5★ 满档值），乘以目标权重并除以 100。满档 5★ 单条词条为 `1.0`，满级四初始词条的 5★ 圣遗物理论上限为 `9.0`。
2. **归一化分 `normalized_score`（0–100）**：`100 × (0.30 × 主词条匹配度 + 0.70 × min(加权有效词条数 / 9.0, 1.0))`。主词条匹配度为「该主词条权重 / 该部位最高接受权重」。整套评分汇总有效词条数，并以缺失部位记 0 的方式对 5 个部位取平均，保持跨配装可比。
3. **约束**：暴击率上限按整套或单件圣遗物的暴击率占比等比折减计入的暴击率；充能下限校验分别给出圣遗物层充能总量、缺口与是否达标。

## 验证

```powershell
cargo test -p artifact-engine --lib
cargo clippy -p artifact-engine --all-targets -- -D warnings
```
