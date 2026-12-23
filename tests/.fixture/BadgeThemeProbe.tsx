//! Isolated probe entry for theme-reactive shared badges and alerts.
import { Text, View, mount } from "nsh";
import { Window } from "nsh/desktop";
import { AlertBanner, PillBadge, RarityBadge, type BadgeTone } from "../../ui/design/components";
import { SPACE_2, SPACE_4 } from "../../ui/design/spacing";
import { p } from "../../ui/design/tokens";
import { META } from "../../ui/design/typography";

function ProbeBadge(props: { tone: BadgeTone }) {
  return (
    <PillBadge
      testID={`badge-pill-${props.tone}`}
      textTestID={`badge-pill-${props.tone}-text`}
      label={props.tone}
      tone={props.tone}
    />
  );
}

function Probe() {
  return (
    <View
      testID="badge-theme-probe"
      style={{
        flex: 1,
        padding: SPACE_4,
        gap: SPACE_2,
        backgroundColor: p().paper,
        alignItems: "flex-start",
      }}
    >
      <ProbeBadge tone="neutral" />
      <ProbeBadge tone="accent" />
      <ProbeBadge tone="positive" />
      <ProbeBadge tone="negative" />
      <ProbeBadge tone="info" />
      <ProbeBadge tone="warning" />
      <ProbeBadge tone="highlight" />
      <ProbeBadge tone="danger" />
      <RarityBadge rarity={5} testID="badge-rarity-5" />
      <RarityBadge rarity={4} testID="badge-rarity-4" />
      <RarityBadge rarity={3} testID="badge-rarity-3" />
      <AlertBanner testID="badge-alert-warning" tone="warning" message="warning" />
      <AlertBanner testID="badge-alert-neutral" tone="neutral" message="neutral" />
      <Text testID="badge-probe-label" style={{ fontSize: META, color: p().mutedInk }}>
        probe
      </Text>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <Probe />
  </Window>
));
