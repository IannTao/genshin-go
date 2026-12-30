// Unified icon endpoint probe: all six page request shapes share one native
// endpoint and the same disk cache through the fixture loopback image server.
import { Text, View, mount, signal } from "nsh";
import { Window } from "nsh/desktop";
import { FixtureMetrics, NativeIcons, ProfileHost } from "genshin-go/native";

const REQUESTS: { label: string; ref: unknown }[] = [
  {
    label: "profile",
    ref: { kind: "character", key: "Traveler", configId: "10000005", rarity: 5 },
  },
  { label: "inventory", ref: { category: "materials", key: "Mora", slot: null } },
  { label: "achievement", ref: { kind: "item", id: 201 } },
  { label: "encyclopedia", ref: { category: "characters", slug: "nahida" } },
  { label: "wishes", ref: { category: "weapons", slug: "mistsplitterreforged" } },
  { label: "daily-note", ref: { kind: "slot", slot: "resin" } },
];

function resultLabel(result: unknown): string {
  if (!result || typeof result !== "object") return "failed";
  const record = result as { status?: unknown; reason?: unknown };
  const status = typeof record.status === "string" ? record.status : "failed";
  return typeof record.reason === "string" && record.reason.length > 0
    ? `${status}:${record.reason}`
    : status;
}

function Probe() {
  const ready = signal(false);
  const results = signal<string[]>([]);
  const served = signal(0);
  const reserved = signal(0);
  const run = () => {
    Promise.all(
      REQUESTS.map(async (entry) => ({
        label: entry.label,
        text: `${entry.label}=${resultLabel(
          await (NativeIcons.icon(entry.ref) as Promise<unknown>),
        )}`,
      })),
    )
      .then((rows) => {
        results.set(rows.map((row) => row.text));
        served.set(FixtureMetrics.profileImageServedCount());
        return Promise.all(
          REQUESTS.map((entry) =>
            NativeIcons.icon(entry.ref) as Promise<unknown>,
          ),
        );
      })
      .then(() => {
        reserved.set(FixtureMetrics.profileImageServedCount());
        ready.set(true);
      });
  };
  return (
    <Window id="main">
      <View style={{ flex: 1, minHeight: 0, minWidth: 0 }}>
        <ProfileHost onReady={run} />
        <View testID="icon-endpoint-ready" style={{ flexShrink: 0 }}>
          <Text>{ready() ? "ready" : "pending"}</Text>
        </View>
        <View testID="icon-endpoint-served" style={{ flexShrink: 0 }}>
          <Text>{`served=${served()}`}</Text>
        </View>
        <View testID="icon-endpoint-reserved" style={{ flexShrink: 0 }}>
          <Text>{`reserved=${reserved()}`}</Text>
        </View>
        <View style={{ flexDirection: "column", flexShrink: 0 }}>
          <Each of={results()} key={(row) => row}>
            {(row) => (
              <View>
                <Text>{row()}</Text>
              </View>
            )}
          </Each>
        </View>
      </View>
    </Window>
  );
}

mount(() => <Probe />);
