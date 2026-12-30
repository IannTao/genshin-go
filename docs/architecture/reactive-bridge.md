# 原生桥接响应式发布与 TSX 订阅生命周期（C2 / #338）

所有原生 `genshin-go/native` 响应式桥接（账户、首页/游戏管理、设置、插件、拥有角色、祈愿）共用同一条发布与订阅链路。页面只消费共享 store 的响应式快照，不再手写 `delivered`/`token`/`active` 竞态守卫，也不在桥接里手写 revision 或监听器槽位。

## 唯一 seam

| 层 | 文件 | 职责 |
| --- | --- | --- |
| Rust 发布/监听 | `crates/workbench/src/reactive_bridge.rs` | 每个通道一个 `ReactiveChannel` 标记类型；`install`、`publish`、`subscribe`、`unsubscribe`、`with_bridge`、`mount_notifications` 统管纯快照比较、revision 盖章、token 注册与 panic 隔离派发 |
| 六个桥接 | `accounts/bridge.rs`、`launcher/home_game_bridge.rs`、`launcher/settings/bridge.rs`、`plugins/bridge.rs`、`profile_bridge.rs`、`wishes/bridge.rs` | 只实现纯 `snapshot()` 投影与动作；`snapshot()` 内不递增 revision；`NativePlugins` 提供 `unsubscribe` 和 `{ token, snapshot }` 订阅回包 |
| 共享元数据 | `crates/workbench/src/{tone.rs,error_text.rs,page_window.rs}` | 全仓唯一 `Tone`/`tone_key` 定义、共享 `Notice`/`NoticeSnapshot` 与分页窗口 `PageWindow` |
| TSX 竞态状态机/store | `ui/shell/native-store.ts` | 单一 `delivered`/`token`/`active`/generation 状态机；引用计数共享订阅；动作回包走同一 revision 守卫 |
| TSX 单例 store | `ui/shell/native-stores.ts` | `accountStore`、`settingsStore`、`homeGameStore`、`pluginsStore`、`wishesStore`、`profileStore` 与 adapter 绑定 |
| 共享 tone/notice | `ui/design/tone.ts` | 唯一 `Tone`/`NoticeTone`/`Notice`/`BadgeTone` 与 `asTone`/`asBadgeTone`/`isAlertTone` |
| 壳层与页面 | `ui/shell/{AppShell,SettingsPage,notification-center,notifications}.tsx`、`ui/home-game/store.ts`、`ui/account/AccountPage.tsx`、`ui/wishes/WishesPage.tsx`、`ui/plugins/PluginsPage.tsx`、`ui/profile/ProfilePage.tsx` | 壳层保留账户/设置/首页三份单订阅并可被页面共享；插件/祈愿页只在可见时 retain 自己的 store；拥有角色页沿用原挂载期订阅生命周期；首页/游戏管理隐藏时回退空快照；不再存在 `ui/shell/uid.ts` 与死通知栏段 |

## Rust 发布状态机

纯快照比较先于 revision 递增；没有监听者时通知 effect 在读取桥接状态或计算快照前短路：

```text
mount_notifications::<C>(compute)         subscribe / with_bridge / current
           │                                        │
           ▼                                        ▼
  listener_count == 0 ? ──yes──► return     pure = compute(bridge)
           │ no                                     │
           ▼                                        ▼
  read bridge (tracked)                    publish: pure == last ?
           │                                 │yes        │no
           ▼                                 ▼           ▼
  compute pure, publish_for_effect      stamp(last, rev) rev += 1
           │                          （不改 pending）   last = pure
           ▼                                         已监听则 pending = stamped
  pure == last ? ──yes──► dispatch pending（若有）
           │no
           ▼
  rev += 1; last = pure; stamped; pending = None
           │
           ▼
  dispatch：逐监听器 catch_unwind post(stamped)；panic 监听器移除
```

契约：

1. **纯快照去重**：`ReactiveChannel::Snapshot: PartialEq`；有 `revision` 字段的通道（设置、插件、祈愿 JSON）由 `ReactiveChannel::stamp` 在发布/返回时盖章，`snapshot()` 本身返回 `revision: 0` 的纯值。相同纯快照不递增 revision、不派发新的快照。
2. **动作派发延迟到响应式回合**：同步原生动作或订阅调用不能直接 `post` 回调（JS 信号回调必须在 mounted effect 的响应式回合运行）。`publish` 比较纯快照后只把最新快照暂存在 `pending`；`mount_notifications` 的 effect 在依赖变化时用 `publish_for_effect` 取回并派发。动作自己的返回值仍即时带上盖章快照供 TSX 立即渲染。
3. **零监听短路**：`mount_notifications` 的 effect 只跟踪 `ListenerSlot` 计数；计数为 0 时直接返回，不读取桥接信号、不计算或序列化快照；首个订阅者注册时 effect 才被唤醒。监听清空时丢弃未派发的 `pending`。
4. **统一 token/退订**：`subscribe` 计算当前纯快照、更新发布基线并暂存待派发快照，再注册新 token 并返回 `(token, stamped)` 作为初始快照；`unsubscribe(token)` 从唯一注册表移除，之后不再回调；`NativePlugins` 提供与另外五个桥接一致的 `{ token, snapshot }` 回包与 `unsubscribe`。
5. **panic 隔离/清理**：派发逐个 `catch_unwind`；单个回调 panic 会被记录并移除该 token，其余监听器继续收到快照；崩溃监听器不再参与后续派发。
6. **六个桥接统一接入**：`AccountChannel`/`HomeGameChannel`/`SettingsChannel`/`PluginsChannel`/`ProfileChannel`/`WishesChannel` 各自提供 bridge/snapshot 关联类型；`profile_bridge` 不再在启动时预先 `prime_cache`（仅测试显式使用），避免零监听时计算快照。

## TSX 订阅状态机

`ui/shell/native-store.ts` 的 `createSubscriptionMachine` 是唯一竞态实现，`createSharedNativeSubscription`/`createNativeStore` 在其上做引用计数与响应式快照：

```text
          retain() (consumers 0→1)                  release() (consumers 1→0)
  idle ─────────────────────────────► active(pending) ──────────────────────► idle
   ▲                                      │  │
   │                                      │  ├─ listener(push) before reply:
   │                                      │  │    delivered=true → onSnapshot(push)
   │                                      │  └─ reply(token, snapshot):
   │                                      │       gen 匹配 → token=token;
   │                                      │       delivered=false 时应用初始快照
   │                                      │
   │         release() 或重订阅：generation++，清理 token，
   └──────── 迟到的 listener/reply 因 gen 不匹配被忽略，迟到 token 补 unsubscribe
```

契约：

- **四条时序**：推送早于订阅回包（`delivered` 抑制旧初始快照）；退订后迟到回包/回调（`generation` + `active` 丢弃，迟到 token 只退订一次）；退订后重订阅（旧回包不会覆盖新 token/快照）；壳/页共享（同一适配器只调用一次 `subscribe`，引用计数归零才 `unsubscribe`，隐藏页释放不解绑壳层仍持有的订阅）。
- **延迟 stale 守卫**：设置/插件/祈愿等带 revision 的 store 在 `apply` 中拒绝低于当前 revision 的动作回包，避免旧动作覆盖新状态。
- **隐藏页释放/恢复**：`useNativeStore(store, active)` 在 `active()` 为真时 `retain`，effect cleanup 自动 `release`；页面隐藏退订、重新可见时通过同一状态机重新订阅并应用初始快照。`ProfilePage` 沿用原有挂载期订阅生命周期（壳层常驻挂载），`PluginsPage`/`WishesPage` 使用 `active()` 可见性 retain。
- **壳层单订阅**：`AppShell` 单次 retain `accountStore`、`settingsStore`、`homeGameStore` 并向侧栏/通知中心/子页提供同一快照；`AccountPage`、`SettingsPage`、`HomePage`/`GamePage` 只读共享 store 与 `apply` 动作回包，不再各自 `subscribe`，消除双倍序列化。`HomeGame` 页面控制器 `ui/home-game/store.ts` 只是共享 store 的薄包装，隐藏页面回退空快照，避免隐藏挂载渲染旧内容。
- **单一 tone/notice**：`ui/design/tone.ts` 是唯一映射与 Notice 形状；`ui/design/components/NoticeBanner.tsx`、`ui/wishes/types.ts`、`ui/profile/types.ts`、`ui/inventory/types.ts` 复用/别名该形状；`ui/shell/notifications.tsx` 只保留会话通知中心的两个转发导出，`ui/shell/uid.ts` 已删除。

## 导航

- 新增原生响应式桥接：先实现纯 `snapshot()`（不写 revision），在 `reactive_bridge` 定义 `ReactiveChannel` 标记类型并复用 `install`/`subscribe`/`unsubscribe`/`with_bridge`/`mount_notifications`；缺少 `unsubscribe` 或出现手写 `BridgeSlot`/`ListenerSlot`/`revision.fetch_add` 会被架构 guard 拦截。
- 新增或修改 TSX 订阅：只通过 `ui/shell/native-stores.ts` 的共享 store 或 `ui/shell/native-store.ts` 工厂，不复制 `delivered`/`token`/`active` 守卫；壳层已订阅的桥接不得在页面再订阅；页面仅需隐藏释放时调用 `useNativeStore`。
- 新增 Notice/tone：使用 `ui/design/tone.ts`（TSX）与 `crates/workbench/src/{tone.rs,error_text.rs}`（Rust），不在页面或桥接内复制映射表。
- 新增分页投影：Rust 统一用 `crate::page_window::PageWindow`；TSX 统一复用 `Pagination`/`pageWindow` 原语。
- 修改桥接或订阅前先读本文件；与 C3（profile 桥接领域拆分）并行时保持 `ProfileChannel` 与共享 store 边界不变。

## 验证与防复发

- Rust 契约：`crates/workbench/src/reactive_bridge.rs` 的 `tests` 覆盖纯快照不增 revision、零监听短路不计算快照、`unsubscribe` 后不回调、panic 监听器隔离与移除，以及 `architecture_guard_keeps_reactive_and_tone_primitives_single`（扫描 Rust 桥接禁止手写 `BridgeSlot`/`ListenerSlot`/`revision.fetch_add`/重复 `tone_key`，扫描 `ui/` 禁止重复 tone 映射、手写 `let delivered`、绕过共享 store 的 `Native*.subscribe`、残留 `uid.ts`/死通知栏段）。
- TSX 契约：`tests/.fixture/tsx-native-store.test.tsx` 用延迟内存 fake adapter 覆盖乱序回包、退订后回包、重订阅、壳/页共享与隐藏页释放/恢复、revision stale 守卫；既有 `tsx-account*`、`tsx-home*`、`tsx-profile*`、`tsx-wishes*`、`tsx-plugin*`、`tsx-game*` 页面夹具继续覆盖真实桥接交互。
- 视觉验收：纯重构不改变视觉与文案；`./scripts/capture-ui.ps1 -Seeded -Page all -OutDir <临时目录>` 与 `./scripts/check-ui-golden.ps1 -Exact` 应保持除已知 account 日期缺口（#343）外其余页面 0 diff。
- 防复发接线：`scripts/check-architecture.ps1` C2（由 `scripts/check-static.ps1` 零豁免调用）已把 Rust 架构 guard 与 TSX tone/订阅 guard 提升为确定性静态检查，并把 `NativePlugins.unsubscribe` 缺失列入桥接模块单测清单；总索引见 [docs/architecture/README.md](README.md)。
