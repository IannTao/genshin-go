// Real Windows window contracts for shared control accessibility and keyboard
// navigation: SelectControl listbox semantics and focus return, the 90-level
// menu, SegmentedControl radio semantics and arrow selection, IconButton
// pressed state, DisclosureSection with reduced motion, and EmptyState title
// weight.
import { expect, open, test } from "nsh/test";

test("shared controls keep keyboard, focus and accessibility contracts in a real Windows window", async () => {
  const app = await open("../ControlsProbe.tsx", {
    width: 1040,
    height: 900,
    colorScheme: "light",
  });

  // SelectControl exposes combobox/listbox/option semantics.
  const trigger = app.accessibility("id:probe-select");
  expect(trigger?.role).toBe("combobox");
  expect(trigger?.name).toBe("探针选项");
  expect(trigger?.expanded).toBe(false);
  expect(app.accessibility("id:probe-icon-pressed")?.pressed).toBe("true");
  expect(app.accessibility("id:probe-icon-unpressed")?.pressed).toBe("false");

  // The trigger takes keyboard focus and opens with Enter.
  await app.type("controls-anchor", "x");
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor("id:probe-select-menu");
  expect(app.accessibility("id:probe-select")?.expanded).toBe(true);
  expect(app.accessibility("id:probe-select-menu")?.role).toBe("listbox");
  expect(app.accessibility("id:probe-select-menu")?.name).toBe("探针选项");
  const initial = app.accessibility("id:probe-option-b");
  expect(initial?.role).toBe("option");
  expect(initial?.selected).toBe(true);
  expect(app.accessibility("id:probe-option-a")?.selected).toBe(false);

  // ArrowDown/ArrowUp/Home/End navigate and Enter selects, restoring focus.
  await app.keyboard.press("arrowdown");
  await app.keyboard.press("arrowdown");
  await app.keyboard.press("enter");
  await app.waitUntil(() => !app.shows("id:probe-select-menu"));
  expect(app.shows("id:probe-select-value >> text:d")).toBe(true);
  expect(app.accessibility("id:probe-select")?.expanded).toBe(false);

  // Enter reopens from the restored trigger focus; navigation wraps/lands.
  await app.keyboard.press("enter");
  await app.waitFor("id:probe-select-menu");
  await app.keyboard.press("arrowup");
  await app.keyboard.press("arrowup");
  await app.keyboard.press("home");
  await app.keyboard.press("end");
  await app.keyboard.press("escape");
  await app.waitFor("id:probe-select-menu", { state: "gone" });
  expect(app.shows("id:probe-select-value >> text:d")).toBe(true);

  // Escape returned focus: Enter reopens, ArrowDown wraps to A, Space selects.
  await app.keyboard.press("enter");
  await app.waitFor("id:probe-select-menu");
  await app.keyboard.press("arrowdown");
  await app.keyboard.press("space");
  await app.waitUntil(() => !app.shows("id:probe-select-menu"));
  expect(app.shows("id:probe-select-value >> text:a")).toBe(true);

  // Selection restored focus too: Enter reopens the menu.
  await app.keyboard.press("enter");
  await app.waitFor("id:probe-select-menu");
  expect(app.accessibility("id:probe-option-a")?.selected).toBe(true);
  await app.keyboard.press("escape");
  await app.waitFor("id:probe-select-menu", { state: "gone" });

  // The 90-option menu can jump to any level with Home/End and is scrollable.
  await app.press("id:probe-level-select");
  await app.waitFor("id:probe-level-menu");
  await app.keyboard.press("end");
  await app.keyboard.press("enter");
  expect(app.shows("id:probe-level-value >> text:90")).toBe(true);
  await app.press("id:probe-level-select");
  await app.waitFor("id:probe-level-menu");
  await app.keyboard.press("home");
  await app.keyboard.press("enter");
  expect(app.shows("id:probe-level-value >> text:1")).toBe(true);
  await app.press("id:probe-level-select");
  await app.waitFor("id:probe-level-menu");
  await app.scroll("id:probe-level-menu", 1000);
  await app.press("id:probe-level-37");
  expect(app.shows("id:probe-level-value >> text:37")).toBe(true);
  await app.waitFor("id:probe-level-menu", { state: "gone" });

  // SegmentedControl is a single-choice radio group with selection on arrows.
  const group = app.accessibility("id:probe-segment");
  expect(group?.role).toBe("radiogroup");
  expect(group?.name).toBe("探针分段");
  const firstRadio = app.accessibility("id:probe-segment-a");
  expect(firstRadio?.role).toBe("radio");
  expect(firstRadio?.checked).toBe("true");
  expect(firstRadio?.selected).toBe(true);
  expect(app.accessibility("id:probe-segment-b")?.checked).toBe("false");

  await app.press("id:probe-segment-a");
  await app.keyboard.press("arrowright");
  expect(app.shows("id:probe-segment-value >> text:b")).toBe(true);
  expect(app.accessibility("id:probe-segment-b")?.checked).toBe("true");
  expect(app.accessibility("id:probe-segment-b")?.selected).toBe(true);
  expect(app.accessibility("id:probe-segment-a")?.checked).toBe("false");
  await app.keyboard.press("arrowdown");
  expect(app.shows("id:probe-segment-value >> text:c")).toBe(true);
  await app.keyboard.press("home");
  expect(app.shows("id:probe-segment-value >> text:a")).toBe(true);
  await app.keyboard.press("end");
  expect(app.shows("id:probe-segment-value >> text:c")).toBe(true);
  await app.keyboard.press("arrowleft");
  expect(app.shows("id:probe-segment-value >> text:b")).toBe(true);

  // Roving tab stop leaves the group with Tab to the next control.
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  expect(app.shows("id:probe-icon-count >> text:1")).toBe(true);

  // DisclosureSection and EmptyState keep their behavior and title weight.
  expect(app.shows("id:probe-disclosure-content")).toBe(false);
  await app.press("id:probe-disclosure-toggle");
  expect(app.shows("id:probe-disclosure-content >> text:折叠内容")).toBe(true);
  expect(app.accessibility("id:probe-disclosure-toggle")?.expanded).toBe(true);
  await app.press("id:probe-disclosure-toggle");
  await app.waitFor("id:probe-disclosure-content", { state: "gone" });
  expect(app.spanStyle("id:probe-empty >> text:空态探针").fontWeight).toBe(600);
  await app.press("id:probe-dialog-open");
  expect(app.shows("id:probe-dialog")).toBe(true);
  expect(app.spanStyle("id:probe-dialog >> text:弹窗标题探针").fontWeight).toBe(600);
  expect(app.accessibility("id:probe-dialog")?.role).toBe("dialog");
  await app.keyboard.press("escape");
  await app.waitFor("id:probe-dialog", { state: "gone" });
  expect(app.texts()).toContain("normal");
});

test("shared controls honor reduced motion in a real Windows window", async () => {
  const app = await open("../ControlsProbe.tsx", {
    width: 1040,
    height: 900,
    colorScheme: "light",
    reducedMotion: true,
  });
  expect(app.texts()).toContain("reduced");
  await app.press("id:probe-disclosure-toggle");
  expect(app.shows("id:probe-disclosure-content >> text:折叠内容")).toBe(true);
  await app.press("id:probe-select");
  await app.waitFor("id:probe-select-menu");
  await app.keyboard.press("arrowdown");
  await app.keyboard.press("enter");
  await app.waitFor("id:probe-select-menu", { state: "gone" });
});
