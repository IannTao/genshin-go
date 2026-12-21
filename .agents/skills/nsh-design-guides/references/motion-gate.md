# Motion Frequency Gate & Duration Standards (Genshin-Go NSH)

> **Provenance & License**: Distilled from `emilkowalski/skills` (`8191efe18fc813cc77854c0b7dc10960d18130fa`, `skills/review-animations/STANDARDS.md`, `skills/remove-animations/SKILL.md`, `skills/review-animations/SKILL.md`, MIT License, Copyright (c) 2026 Emil Kowalski) and adapted for Genshin-Go's Native Shell (`nsh` `=0.10.1`) Windows desktop workbench (`Operate` mode).

Motion exists to explain state transitions, establish spatial origin, or soften jarring layout jumps—never as ambient decoration. In a daily desktop utility opened repeatedly, **restraint beats flair**: unnecessary latency across 100+ interactions a day makes the tool feel sluggish.

---

## 1. The Frequency Gate (动效频率闸门)

Pass every planned or existing state change through this gate **before** adding a transition, motion, spring, or `LayoutAnimation`:

```text
Triggered by keyboard (Tab / Shift+Tab / Enter / Esc / shortcut / arrow jump / focus move)?
└── Yes ──▶ 0ms (NO ANIMATION). Keyboard paths must feel instant.

Seen 100+ times/day (primary sidebar nav, settings/sub-tabs, route changes, frequent filter switches)?
└── Yes ──▶ 0ms (NO ANIMATION). Any duration at this frequency reads as delay.

Functional data read or updated continuously (gacha tables, achievement counts, playtime stats, progress rows)?
└── Yes ──▶ 0ms by default. Never replay mount/wave animations on data ticks or recycled cells.
            Only animate an explicit user-triggered delta if motion directly aids tracking.

Has a concrete UX purpose (press feedback, origin continuity, state clarity, preventing a teleport)?
├── No  ──▶ Rare, first-time milestone only?
│           ├── Yes ──▶ Optional subtle delight (stay within duration ceiling).
│           └── No  ──▶ 0ms (DO NOT ADD / DELETE).
└── Yes ──▶ Seen tens of times/day (hover wash, button press, switch thumb, row hover)?
            ├── Yes ──▶ REDUCE: <= 160ms minimal feedback (color wash, opacity, or active scale 0.97).
            └── No  ──▶ Occasional overlay/structural transition (dialog, popover, toast, user-triggered sidebar collapse)?
                        └── Standard motion: 150-250ms (dialog/drawer/toast exception cap 350ms, max <= 400ms; exit faster than enter).
```

### Workbench Frequency Policy Table

| Frequency Tier | Desktop Examples | Decision & Budget |
| --- | --- | --- |
| **Keyboard-initiated** | Focus ring move, `Tab`/`Esc`/`Enter`, shortcuts | **0ms (strictly prohibited)** |
| **High-frequency (100+/day)** | Sidebar page switch, tab strip switch, route change, filter chip toggle | **0ms (instant swap)** |
| **Functional data** | Gacha count tables, achievement lists, playtime bars refreshing | **0ms (no replay on tick/scroll/mount)** |
| **Medium-frequency (tens/day)** | Hover washes, button press feedback, switch state toggle | **<= 160ms** micro-feedback (`ease` wash or `scale(0.97)`) |
| **Occasional** | High-risk `confirm_dialog`, trigger-anchored `Popover`/menu, toast, user-initiated sidebar collapse (`LayoutAnimation`) | **150–250ms** (modal/drawer/toast cap **<= 350ms**, never > 400ms) |
| **Rare / first-time** | Onboarding confirmation, milestone completion feedback | Restrained delight; stay under 350ms and honor `reduce_motion()` |

### Arbitration with [design-guides.md](design-guides.md)

Where general NSH examples in [design-guides.md](design-guides.md) (such as 360–500ms reveals, 50ms-staggered list waves on entry, or animated sliding tabs) fall on a keyboard-driven, functional-data, or 100+/day desktop workbench path, **this Frequency Gate wins**. Writing `None — instant swap (high-frequency / keyboard path)` in the Motion Inventory is valid, expected, and preferred over unrequested motion.

---

## 2. Duration & Easing Rules (时长与缓动准则)

### Duration Budgets

- **Hard ceiling**: Regular UI controls stay **strictly `< 300ms`**. Only dialogs, drawers, sheets, and toasts may reach `200–350ms` (absolute exception cap `400ms`).
- **Desktop pointer calibration**: Desktop pointers move faster than touch—prefer crisp `120–200ms` feedback over mobile timings.
- **Asymmetric enter / exit**: Exit / dismissal is always faster than enter (e.g., dialog enters in `200ms` and exits in `150ms`; user hold/decision can be deliberate while system release snaps back in `<= 200ms`).
- **Tooltip sequence**: Only the initial toolbar tooltip delays/animates in (`125–200ms`); consecutive sibling tooltips while hovering across a group appear immediately without delay or re-animation.

| Element / Change | Budget | Notes |
| --- | --- | --- |
| Button / control hover wash | `0–120ms` | Color/opacity wash only; never resize control or neighbors |
| Button / icon press scale | `100–160ms` | Scale `0.97` (icon button `0.95`) while pressed |
| Switch / toggle state | `120–160ms` | Smooth interruptible transition; `0ms` when keyboard-toggled |
| Tooltips / compact popovers | `125–200ms` (exit `120–150ms`) | Anchor transform origin near trigger |
| Menus / dropdowns / selects | `150–220ms` (exit `120–160ms`) | Slide `4–8pt` from trigger side + `scale(0.95)` + fade |
| Confirm dialogs / sheets | `200–300ms` (cap `350ms`; exit `150–200ms`) | Centered scale from `0.95–0.97` + backdrop fade |
| Toast / transient banner | `200–350ms` (cap `400ms`) | Enter/exit from resting edge |

### Easing Decision Order

1. **Entering or exiting overlays / labels**: **`ease-out`** — fast initial response, gentle settle (`cubic-bezier(0.23, 1, 0.32, 1)` or soft settle `cubic-bezier(0.22, 1, 0.36, 1)`).
2. **Moving or morphing continuously on screen** (e.g., user-initiated sidebar collapse): **`ease-in-out`** (`cubic-bezier(0.77, 0, 0.175, 1)`).
3. **Hover / subtle color wash**: **`ease`**.
4. **Continuous progress / determinate bars**: **`linear`**.
5. **Default**: **`ease-out`**.

**Never use `ease-in` on UI transitions.** Starting slow delays the exact initial frames where the user's eye expects acknowledgment.

---

## 3. Physicality, Interruptibility & NSH Rust Rules

- **Never start from `scale(0)`**: Physical objects do not materialize from zero area. Overlays enter from `scale(0.95)` (or `0.90–0.97`) + `opacity: 0` (plus an optional `4–8pt` slide for menus/popovers).
- **Origin matches source**: Popovers, dropdown menus, and tooltips anchor scale/slide toward their trigger corner; viewport-centered `confirm_dialog`s remain centered.
- **No `transition: all` / layout-thrashing animations**: Animate only GPU-friendly channels (`opacity`, `transform`, colors). Never animate `width`, `height`, `padding`, `margin`, or scroll offsets frame-by-frame—use `LayoutAnimation` once before an explicit user-triggered layout update (like sidebar toggle), not on window resize.
- **Interruptibility**: Frequent toggles, toasts, and user-driven sweeps must use interruptible NSH transitions or critically damped `Spring`s so reverse inputs continue smoothly from the current value instead of snapping back to zero.
- **Create NSH motion handles once**: Instantiate motion/spring state once inside the `#[component]` body, never inside reactive closures or callbacks that re-run.
- **Honor `reduce_motion()` everywhere**: When `reduce_motion()` is active, transitions snap to `0ms`, scales drop (`1.0`), `LayoutAnimation` skips interpolation, and any ambient `Shader` pauses (`paused`), while every state remains visually distinct.

---

## 4. Motion Inventory Template & Review Gate

Every PR or screen change with visual surfaces must update [DESIGN.md](../../../../DESIGN.md) Section 07 (or list per-screen rows before implementation) and verify each row in `./scripts/capture-ui.ps1` / the running app:

```markdown
| Interaction / State Change | Frequency | Gate Decision | NSH Tool, Tokens & Exit | `reduce_motion()` |
| --- | --- | --- | --- | --- |
| Example: Delete confirmation dialog | Occasional | Standard (enter 200ms / exit 150ms) | Backdrop fade + centered scale 0.95->1.0, strong `ease-out` | Instant swap |
| Example: Sidebar nav / tab switch | 100+/day | 0ms (High-frequency & keyboard) | No animation (`0ms`) | Instant swap |
```

### Remedial Preference Hierarchy (when reviewing existing/new motion)

1. **Delete** motion on keyboard actions, 100+/day surfaces, static/ticking data, or unmotivated decoration.
2. **Reduce** duration (`< 300ms`), displacement (`<= 8pt`), or animated property count.
3. **Fix easing**: replace `ease-in` with strong `ease-out`.
4. **Fix physicality/origin**: replace `scale(0)` with `scale(0.95) + opacity: 0`; anchor trigger-bound popovers.
5. **Ensure interruptibility**: replace one-shot keyframes on repeatable triggers with interruptible transitions/springs.
6. **Move off layout properties**: switch to `opacity` / `transform` / color tokens.
7. **Complete accessibility**: enforce `!reduce_motion()` guards and clear rest contrast.

### Review Verdict Criteria

- **Block** on any of:
  - Animation on a keyboard shortcut, focus move, `Tab`/`Esc`/`Enter`, or 100+/day core switch
  - `ease-in` easing or `scale(0)` entrance on any UI element
  - Regular UI animation exceeding `300ms` (or exception modal/toast exceeding `400ms`)
  - Exit slower than enter on dismissible overlays, or center-origin on a trigger-bound popover
  - Missing `reduce_motion()` fallback, repeated motion instantiation inside reactive closures, or animating layout dimensions continuously
- **Approve** only when all entries pass the Frequency Gate, stay within duration/easing bounds, keep origin/interruptibility sound, and preserve full clarity under `reduce_motion()`.
