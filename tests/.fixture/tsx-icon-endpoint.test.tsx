// Unified native icon endpoint contract across all six icon page shapes.
import { expect, open, test } from "nsh/test";

function metric(app: Awaited<ReturnType<typeof open>>, name: string): number {
  const prefix = `${name}=`;
  const match = app.texts().find((text) => text.startsWith(prefix));
  return Number(match?.slice(prefix.length) ?? "0");
}

test("loads all six page icon request shapes through NativeIcons and reuses the shared cache", async () => {
  const app = await open("./IconEndpointProbe.tsx", {
    width: 1200,
    height: 900,
    colorScheme: "light",
  });
  await app.waitFor("id:icon-endpoint-ready >> text:ready", { timeout: 15000 });
  for (const label of [
    "profile",
    "inventory",
    "achievement",
    "encyclopedia",
    "wishes",
    "daily-note",
  ]) {
    expect(app.texts()).toContain(`${label}=ready`);
  }
  const served = metric(app, "served");
  expect(served).toBeGreaterThan(0);
  expect(metric(app, "reserved")).toBe(served);
}, 90000);
