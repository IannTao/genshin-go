# NSH Design Acceptance Checklists (Genshin-Go)

> **Provenance & License**: 摘自上游 `longbridge/nsh@b799cb02bf7b01ffec81b2d2df6b42fee56f9b74` 的 `design-guides.md` 验收清单段落（MIT License）。上游通用指南正文已按 #352 盲测结果移除；本文件只保留 Accessibility / Finishing / Design review 三组验收 checklist，并遵循 [DESIGN.md](../../../../DESIGN.md)「权威来源与冲突仲裁」与 [motion-gate.md](motion-gate.md)。

## Accessibility checklist

Before considering a screen complete, verify every item; any failure blocks finishing:

- every action is reachable and operable by keyboard, touch, and screen reader;
- focus order follows visual and task order;
- focus remains visible and is restored after overlays;
- controls have accessible names; icon-only controls use tooltips when their meaning, scope, or shortcut needs
  explanation;
- text and meaningful boundaries have sufficient contrast;
- status is not communicated by color alone;
- disabled and read-only states are distinguishable;
- labels, errors, and descriptions remain near their controls;
- content remains usable with longer translations, right to left, and larger text;
- every action can be completed with the keyboard alone, with visible focus, and with a screen reader;
- touch targets are at least 44 × 44pt on iOS and 48 × 48dp on Android, and pointer targets are comfortably sized
  even in a dense layout.

## Finishing checklist

The review checklist below asks whether the design made the right decisions; this one checks the execution, item by
item, on the running app. It checks consistency with the app's own design system (its tokens, sizes, radii and motion),
not particular numbers: the same guide serves every app's style. Run it on every screen the work added or changed, against screenshots in light and dark, and
report each group as passed or as what was fixed. A group not checked is not passed.

**Radius**
- [ ] Every radius comes from the theme's scale (`rounded-(--radius)`, the app's named tokens, `rounded-sm` …
  `rounded-2xl`); no one-off values.
- [ ] The scale has a clear order: the largest surfaces (a composer, a card, a sheet) softest, controls next, small
  parts (badges, icons, checkboxes) tightest; small buttons do not become pills.
- [ ] Nested shapes are concentric: inner radius ≈ outer radius − gap.
- [ ] `rounded-full` only on intentional circles and pills; no rectangle has a radius near half its height by accident.
- [ ] Children, selection fills and scrolled content stay inside the rounded corners.

**Typography**
- [ ] Every size is a step of the type scale (`text-xs` … `text-xl` and the app's display sizes); no literal font sizes.
- [ ] Hierarchy uses at most three or four sizes and two weights per screen; bold and color stay scarce.
- [ ] The UI font for interface text, monospace only for code, identifiers, shortcuts and aligned numbers.
- [ ] Secondary text uses `muted-foreground`, not a smaller size alone; nothing below 12pt for reading.
- [ ] Long text truncates or wraps on purpose; it works at a larger text size.

**Spacing and gaps**
- [ ] Every gap and padding is a step of the spacing scale; no literal points except audited exceptions.
- [ ] Gaps grow with the distance of the relationship: parts of a control < related controls < one group < groups in
  a section < sections. Equal gaps mean equal relationships.
- [ ] Padding belongs to the component, gaps to the parent; no doubled insets.
- [ ] Peers share alignment spines; repeated rows keep their columns; leading and trailing written as start / end.

**Alignment**
- [ ] Each surface has a few named spines (leading and trailing content edges, a baseline or center line per band,
  fixed lanes); every element at one level sits on one of them.
- [ ] Sibling regions (header, toolbar, rows, empty state, footer) share one content inset; nested levels return
  exactly to the parent spine.
- [ ] Repeated rows keep fixed lanes for icon, label, metadata, numbers and trailing actions; a missing icon or badge
  does not move the rest (icons centered in a fixed slot).
- [ ] Mixed text sizes in a row align by baseline; icons and text by center line; numbers end-aligned with
  `tabular-nums`.
- [ ] Equal edges and gaps are equal to the rendered pixel at the window sizes, text sizes and scales checked; a
  difference is fixed at its shared owner, never with a literal offset.
- [ ] Indentation only for real hierarchy; `justify-between` only when both sides own opposite edges.
- [ ] Hairlines drawn once by the boundary's owner; scrollbars at the scrolling region's trailing edge.

**Color and surfaces**
- [ ] Every color is a theme token; no raw hex, RGB or palette classes in presentation code.
- [ ] One primary action per surface; strong color, badges and alerts scarce.
- [ ] Popups share one surface treatment; shadows only on what floats; base regions separated by background and hairlines.
- [ ] Light and dark are balanced; no leftover colors of an earlier palette.

**Hover**
- [ ] Every pressable element on desktop and web answers hover; nothing that cannot be pressed reacts to it.
- [ ] Hover is a quiet wash (a `muted` / `accent` background, a slightly stronger border or text), weaker than
  selected and pressed, the same treatment for every control of one kind.
- [ ] Hover does not change size, weight, padding or layout, and does not move neighbors; it does not reveal the
  only way to reach an action (it is also in a menu or keyboard).
- [ ] It comes in fast (`instant`, ease-out) and leaves without lag; it is absent on touch (no stuck hover after a tap).
- [ ] Rows: the wash fills the row's full hit area, inside the list's radius, and does not double with selection.

**Pressed**
- [ ] Every pressable element has a pressed state the app styles (`active:` / `activeStyle`), visible within the
  frame of the touch or click, stronger than hover.
- [ ] Buttons scale slightly (0.97, icon buttons 0.95) and/or deepen their wash on the soft settle; rows and list
  items deepen their background instead of scaling.
- [ ] The pressed state covers the whole hit area, keeps the label readable, and does not shift layout.
- [ ] Releasing outside cancels without firing; a control owning a menu stays visibly open until the menu closes.
- [ ] Disabled controls show neither hover nor pressed.

**The `ui` layer**
- [ ] The app has a `ui` module with the core set, shown in every variant, size and state on one page.
- [ ] Feature code uses only `ui` components and layout primitives: no controls imported from `nsh/base`, no colors,
  radii, paddings or font sizes, no controls hand-built from pressable views.
- [ ] Every new look or behavior a feature needed was added to `ui` as a variant, size or component.
- [ ] Every `ui` control wraps its `nsh/base` counterpart ("Build each `ui` control on its `nsh/base` counterpart");
  none is rebuilt from a view and a pressable.
- [ ] Select and combobox popups are as wide as their trigger on desktop and web.
- [ ] Every icon comes from the `ui` `Icon` component; no text characters or emoji used as icons in GUI targets.
- [ ] Buttons, tabs, menu items and rows show the default cursor, never the text cursor.

**Component standards**
- [ ] Each styled control takes one `size` that sets its height, padding, text, icon and radius together; heights
  and paddings match across buttons, inputs, selects and toolbars of one size.
- [ ] State colors come from per-variant tokens (normal, hover, active); selected and menu-open share one style.
- [ ] Popups share one surface; focus rings sit outside the border with room to show.
- [ ] Nested menu items are a `Submenu` that cascades beside its row; no row of a menu expands its items in place.

**Other states**
- [ ] Focus-visible rings on every keyboard-reachable control, outside the clip; selected, disabled and loading
  distinct from each other and from hover.
- [ ] Icon-only buttons are square, the same size within a group, and have an accessibility label.
- [ ] One icon family, one stroke weight, sizes from the scale.

**Motion and sound**
- [ ] The screen's motion inventory exists and every line was verified in the running app ("Motion inventory").
- [ ] Durations and easings come from the app's motion tokens; nothing moves without a reason; reduced motion checked.
- [ ] Sound only if the app calls for it, at completed changes, quiet, and the screen works silent.

**Accessibility and keyboard (blocking)**
- [ ] The main task completes with the keyboard alone: Tab order follows the screen, arrows within groups, Enter /
  Space activate, Escape closes; focus visible and returned after overlays.
- [ ] Every control has a role and name (icon-only included), states exposed; checked with a screen reader on one
  target.
- [ ] Nothing relies on color, motion or sound alone; contrast holds in light and dark.

**Platforms**
- [ ] Desktop and web share one design; mobile follows iOS / Android sizes and navigation (44pt / 48dp targets,
  sheets, back); TUI works by keyboard on whole cells in 16 colors.
- [ ] Desktop windows draw their own title bar in the app's theme (hidden system bar, controls' room from
  `titleBar()`, drag region kept); no OS-colored strip above the app.
- [ ] On macOS the app sets its own application menu: app menu with Settings… and Quit, Edit, View, the app's own
  menus, Window and Help; every `keymap` command appears there with its shortcut and enabled state.

**Platforms and states of content**
- [ ] Empty, loading, error and long-content states designed, not left blank.
- [ ] Checked at the minimum window size or a phone width, at a larger text size, and on each target platform.

## Design review checklist

A review does not inventory components; it judges whether the interface made the right decisions. Ask, in order:

1. **Is the task clear?** Can a new user recognize the purpose, primary action, and next step without learning,
   guessing, or experimenting?
2. **Does every action keep its promise?** Do the label, control, state, scope, feedback, and result describe one
   consistent outcome?
3. **Is hierarchy decisive and restrained?** Does the core feature receive the space it deserves while strong color,
   bold type, badges, alerts, and primary buttons remain scarce?
4. **Could the interface do less, better?** Can an entry point, option, or state be removed, combined, or deferred
   without weakening the complete task?
5. **Is the structure exact?** Do peers share alignment spines, equal gaps stay equal to the rendered pixel, and
   scrollbars sit at the edge of their actual scrolling region?
6. **Does it follow the component system?** Do standard controls retain their geometry, states, keyboard behavior, and
   dismissal model, with appearance supplied by theme and scale tokens?
7. **Does it remain usable in every state and constraint?** Verify keyboard, touch and focus behavior,
   empty/loading/failure/permission states, longer translations, larger text, right to left, both appearances,
   minimum window size, and reduced motion.
8. **Does motion explain the change?** Is there a motion inventory for every changed screen, each line verified? Do presses, swaps, popups, selections and arriving content move with the
   app's motion tokens, natively, interruptibly, and not at all with reduced motion, while nothing moves without a
   reason?
9. **Has it been tested on real platforms?** Complete the task with real components, copy, and representative content
   on each platform it ships to (`nsh run --target …`, `nsh test --target …`)—not only an ideal screenshot.
