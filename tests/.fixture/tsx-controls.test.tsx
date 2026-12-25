// Headless TSX contract for shared control semantics and static accessibility
// states (the real-window keyboard flow lives in .windows/tsx-controls.test.tsx).
import { expect, open, test } from "nsh/test";

test("shared controls expose accessible roles, states and heading weights", async () => {
  const app = await open("./ControlsProbe.tsx", {
    width: 1040,
    height: 900,
    colorScheme: "light",
  });

  const trigger = app.accessibility("id:probe-select");
  expect(trigger?.role).toBe("combobox");
  expect(trigger?.name).toBe("探针选项");
  expect(trigger?.expanded).toBe(false);

  await app.press("id:probe-select");
  await app.waitFor("id:probe-select-menu");
  expect(app.accessibility("id:probe-select")?.expanded).toBe(true);
  expect(app.accessibility("id:probe-select-menu")?.role).toBe("listbox");
  expect(app.accessibility("id:probe-option-b")?.role).toBe("option");
  expect(app.accessibility("id:probe-option-b")?.selected).toBe(true);
  await app.press("id:probe-option-c");
  expect(app.shows("id:probe-select-menu")).toBe(false);
  expect(app.shows("id:probe-select-value >> text:c")).toBe(true);

  expect(app.accessibility("id:probe-icon-pressed")?.pressed).toBe("true");
  expect(app.accessibility("id:probe-icon-unpressed")?.pressed).toBe("false");

  expect(app.accessibility("id:probe-segment")?.role).toBe("radiogroup");
  expect(app.accessibility("id:probe-segment-a")?.role).toBe("radio");
  expect(app.accessibility("id:probe-segment-a")?.checked).toBe("true");
  await app.press("id:probe-segment-c");
  expect(app.accessibility("id:probe-segment-c")?.checked).toBe("true");
  expect(app.accessibility("id:probe-segment-a")?.checked).toBe("false");

  expect(app.spanStyle("id:probe-empty >> text:空态探针").fontWeight).toBe(600);
  await app.press("id:probe-dialog-open");
  expect(app.shows("id:probe-dialog")).toBe(true);
  expect(app.spanStyle("id:probe-dialog >> text:弹窗标题探针").fontWeight).toBe(600);
  await app.press("id:probe-dialog-cancel");
  expect(app.shows("id:probe-dialog")).toBe(false);
});
