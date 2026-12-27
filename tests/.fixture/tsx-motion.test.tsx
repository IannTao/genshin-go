// Motion contracts for issue 309: single token source, reduceMotion guards,
// native tooltip grace, interruptible overlay/dialog states, keyboard vs
// pointer switch and Collapsible disclosure behavior.
import { expect, open, test } from "nsh/test";
import * as motion from "../../ui/design/motion";

test("motion tokens match the single-source specification", () => {
  expect(motion.MOTION_NONE_MS).toBe(0);
  expect(motion.MOTION_HOVER_MS).toBe(120);
  expect(motion.MOTION_PRESS_MS).toBe(120);
  expect(motion.MOTION_TOGGLE_MS).toBe(150);
  expect(motion.MOTION_SEGMENT_MS).toBe(160);
  expect(motion.MOTION_POPOVER_ENTER_MS).toBe(160);
  expect(motion.MOTION_POPOVER_EXIT_MS).toBe(120);
  expect(motion.MOTION_DIALOG_ENTER_MS).toBe(200);
  expect(motion.MOTION_DIALOG_EXIT_MS).toBe(150);
  expect(motion.MOTION_DRAWER_ENTER_MS).toBe(220);
  expect(motion.MOTION_DRAWER_EXIT_MS).toBe(150);
  expect(motion.MOTION_TOAST_ENTER_MS).toBe(180);
  expect(motion.MOTION_TOAST_EXIT_MS).toBe(140);
  expect(motion.MOTION_LAYOUT_MS).toBe(200);
  expect(motion.MOTION_TOOLTIP_DELAY_MS).toBe(150);
  expect(motion.MOTION_TOOLTIP_GRACE_MS).toBe(300);
  expect(motion.EASE_OUT_STRONG).toEqual([0.23, 1, 0.32, 1]);
  expect(motion.EASE_OUT_SOFT).toEqual([0.22, 1, 0.36, 1]);
  expect(motion.EASE_IN_OUT).toEqual([0.77, 0, 0.175, 1]);
  expect(motion.EASE_OUT_STRONG_CSS).toBe("cubic-bezier(0.23, 1, 0.32, 1)");
  expect(motion.EASE_OUT_SOFT_CSS).toBe("cubic-bezier(0.22, 1, 0.36, 1)");
  expect(motion.EASE_IN_OUT_CSS).toBe("cubic-bezier(0.77, 0, 0.175, 1)");
  expect(motion.SPRING_DISCLOSURE).toEqual({ stiffness: 420, damping: 41, mass: 1 });
  expect(motion.SPRING_DRAG_SETTLE).toEqual({ stiffness: 360, damping: 35, mass: 1 });
  expect(motion.MOTION_SCALE_FROM).toBe(0.96);
  expect(motion.MOTION_POPOVER_OFFSET).toBe(6);
  expect(motion.MOTION_DRAWER_TRAVEL).toBe(28);
});

test("shared tooltip honors the native 300ms sibling hover grace", async () => {
  const app = await open("./MotionProbe.tsx", {
    width: 900,
    height: 700,
    colorScheme: "light",
    platform: "windows",
  });
  await app.hover("id:probe-tip-a");
  await app.waitFor("text:提示甲", { timeout: 1500 });
  await app.wait(120);
  await app.hover("id:probe-tip-b");
  await app.wait(100);
  expect(app.texts()).toContain("提示乙");
});

test("popover, select and dialog interrupt exit reversals from current state", async () => {
  const app = await open("./MotionProbe.tsx", {
    width: 900,
    height: 700,
    colorScheme: "light",
    platform: "windows",
    clock: {},
  });
  app.clock.pause();

  // Popover: close then immediately reopen while the exit animation is held.
  await app.press("id:probe-popover-open");
  expect(app.shows("id:probe-popover-panel")).toBe(true);
  await app.press("id:probe-popover-close");
  await app.press("id:probe-popover-open");
  expect(app.shows("id:probe-popover-panel")).toBe(true);
  await app.press("id:probe-popover-close");
  await app.press("id:probe-popover-open");
  app.clock.resume();
  await app.clock.runFor(300);
  expect(app.shows("id:probe-popover-panel")).toBe(true);
  expect(app.viewStyle("id:probe-popover-panel")?.effectiveOpacity ?? 0).toBeGreaterThan(0.95);
  await app.press("id:probe-popover-close");
  await app.clock.runFor(200);
  expect(app.shows("id:probe-popover-panel")).toBe(false);

  // SelectControl: choosing starts exit; reopening interrupts it.
  app.clock.pause();
  await app.press("id:probe-motion-select");
  expect(app.shows("id:probe-motion-select-menu")).toBe(true);
  await app.press("id:probe-motion-option-b");
  expect(app.shows("id:probe-select-value >> text:b")).toBe(true);
  await app.press("id:probe-motion-select");
  expect(app.shows("id:probe-motion-select-menu")).toBe(true);
  app.clock.resume();
  await app.clock.runFor(250);
  expect(app.shows("id:probe-motion-select-menu")).toBe(true);
  await app.press("id:probe-motion-select");
  await app.clock.runFor(200);
  expect(app.shows("id:probe-motion-select-menu")).toBe(false);

  // ModalDialog: cancel then reopen from the restored trigger while exiting.
  app.clock.pause();
  await app.press("id:probe-dialog-open");
  expect(app.shows("id:probe-motion-dialog")).toBe(true);
  await app.press("id:probe-motion-dialog-cancel");
  await app.keyboard.press("mod+shift+r");
  expect(app.shows("id:probe-motion-dialog")).toBe(true);
  app.clock.resume();
  await app.clock.runFor(300);
  expect(app.shows("id:probe-motion-dialog")).toBe(true);
  expect(app.viewStyle("id:probe-motion-dialog-card")?.effectiveOpacity ?? 0).toBeGreaterThan(0.95);
  await app.keyboard.press("escape");
  await app.clock.runFor(200);
  expect(app.shows("id:probe-motion-dialog")).toBe(false);
});

test("reduced motion falls back to instant overlay, select and dialog states", async () => {
  const app = await open("./MotionProbe.tsx", {
    width: 900,
    height: 700,
    colorScheme: "light",
    platform: "windows",
    reducedMotion: true,
    clock: {},
  });
  app.clock.pause();

  await app.press("id:probe-popover-open");
  expect(app.shows("id:probe-popover-panel")).toBe(true);
  expect(app.viewStyle("id:probe-popover-panel")?.effectiveOpacity ?? 0).toBe(1);
  await app.press("id:probe-popover-close");
  expect(app.shows("id:probe-popover-panel")).toBe(false);

  await app.press("id:probe-motion-select");
  expect(app.shows("id:probe-motion-select-menu")).toBe(true);
  expect(app.viewStyle("id:probe-motion-select-menu")?.effectiveOpacity ?? 0).toBe(1);
  await app.press("id:probe-motion-option-b");
  expect(app.shows("id:probe-motion-select-menu")).toBe(false);

  await app.press("id:probe-dialog-open");
  expect(app.shows("id:probe-motion-dialog")).toBe(true);
  expect(app.viewStyle("id:probe-motion-dialog-card")?.effectiveOpacity ?? 0).toBe(1);
  await app.press("id:probe-motion-dialog-cancel");
  expect(app.shows("id:probe-motion-dialog")).toBe(false);
});

async function createUidSpace(
  app: Awaited<ReturnType<typeof open>>,
  uid: string,
) {
  await app.press("id:nav-account");
  if (!app.shows("id:game-uid")) {
    if (app.shows("id:account-overview-empty")) {
      await app.press("id:account-empty-create");
    } else if (!app.shows("id:account-spaces-panel")) {
      await app.press("id:account-uid-switcher-toggle");
      await app.waitFor("id:account-spaces-panel");
    }
  }
  await app.type("game-uid", uid);
  await app.press("id:account-create-uid");
  await app.waitUntil(() => app.shows(`id:account-active-uid >> text:UID ${uid}`));
}

test("wish pool keyboard reorder stays instant and drag reorder persists spring settle", async () => {
  const app = await open(".", { clock: {}, width: 1280, height: 900, platform: "linux" });
  await createUidSpace(app, "123450309");
  await app.press("模拟祈愿记录");
  await app.waitFor("已写入祈愿样本");
  await app.press("重新打开启动器");
  await app.press("id:nav-wishes");
  await app.waitFor("id:wish-overview-grid");
  const order = () =>
    ["character", "weapon", "chronicled", "standard"]
      .map((key) => ({ key, x: app.layout(`id:wish-pool-${key}`)?.x ?? 0 }))
      .sort((left, right) => left.x - right.x)
      .map((item) => item.key);
  expect(order()).toEqual(["character", "weapon", "chronicled", "standard"]);

  // Keyboard ←/→ reorders with 0ms (no spring/timing wait).
  await app.press("id:wish-pool-character-grip");
  await app.keyboard.press("arrowright");
  expect(order()).toEqual(["weapon", "character", "chronicled", "standard"]);
  await app.keyboard.press("arrowleft");
  expect(order()).toEqual(["character", "weapon", "chronicled", "standard"]);

  // Pointer drag uses PanResponder + pan values and SPRING_DRAG_SETTLE.
  await app.drag("id:wish-pool-character-grip", "id:wish-pool-standard");
  await app.waitUntil(
    () => order().join(",") === "weapon,chronicled,standard,character",
    { timeout: 5000 },
  );
});

test("toggle switch keyboard and pointer paths update state; disclosure reveal works", async () => {
  const app = await open("./MotionProbe.tsx", {
    width: 900,
    height: 700,
    colorScheme: "light",
    platform: "linux",
  });
  expect(app.shows("id:probe-switch-value >> text:false")).toBe(true);
  await app.press("id:probe-motion-switch");
  expect(app.shows("id:probe-switch-value >> text:true")).toBe(true);
  expect(app.accessibility("id:probe-motion-switch")?.checked).toBe("true");
  await app.press("id:probe-switch-focus");
  await app.keyboard.press("enter");
  expect(app.shows("id:probe-switch-value >> text:false")).toBe(true);
  await app.keyboard.press("space");
  expect(app.shows("id:probe-switch-value >> text:true")).toBe(true);

  await app.press("id:probe-grip-focus");
  await app.keyboard.press("arrowright");
  expect(app.shows("id:probe-grip-key-count >> text:1")).toBe(true);
  await app.press("id:probe-grip");
  await app.keyboard.press("arrowright");
  expect(app.shows("id:probe-grip-key-count >> text:2")).toBe(true);

  expect(app.shows("id:probe-motion-disclosure-content")).toBe(false);
  await app.press("id:probe-motion-disclosure-toggle");
  expect(app.shows("id:probe-motion-disclosure-content >> text:折叠正文")).toBe(true);
  await app.press("id:probe-motion-disclosure-toggle");
  expect(app.shows("id:probe-motion-disclosure-content")).toBe(false);
});
