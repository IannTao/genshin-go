//! Isolated probe entry for theme-reactive shared badges and alerts.
import { Text, View, mount } from "nsh";
import { Window } from "nsh/desktop";
import {
  AlertBanner,
  LoadingNote,
  PillBadge,
  RarityBadge,
  RarityIcon,
  type BadgeTone,
} from "../../ui/design/components";
import { ICON_STAR } from "../../ui/design/icons";
import { SPACE_2, SPACE_4 } from "../../ui/design/spacing";
import { p, type RarityLevel } from "../../ui/design/tokens";
import { META } from "../../ui/design/typography";

const RARITIES: readonly RarityLevel[] = [1, 2, 3, 4, 5];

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
      <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
        <ProbeBadge tone="neutral" />
        <ProbeBadge tone="accent" />
        <ProbeBadge tone="positive" />
        <ProbeBadge tone="pending" />
        <ProbeBadge tone="negative" />
        <ProbeBadge tone="info" />
        <ProbeBadge tone="warning" />
        <ProbeBadge tone="highlight" />
        <ProbeBadge tone="danger" />
        <ProbeBadge tone="limited" />
        <ProbeBadge tone="offBanner" />
      </View>
      <RarityBadge rarity={5} testID="badge-rarity-5" />
      <RarityBadge rarity={4} testID="badge-rarity-4" />
      <RarityBadge rarity={3} testID="badge-rarity-3" />
      <View style={{ flexDirection: "row", gap: SPACE_2 }}>
        <Each of={RARITIES} key="index">
          {(rarity) => (
            <RarityIcon
              rarity={rarity()}
              size={40}
              placeholder={ICON_STAR}
              testID={`rarity-icon-${rarity()}`}
              placeholderTestID={`rarity-icon-${rarity()}-placeholder`}
              accessibilityLabel={`${rarity()} 星图标`}
            />
          )}
        </Each>
      </View>
      <AlertBanner testID="badge-alert-warning" tone="warning" message="warning" />
      <AlertBanner testID="badge-alert-neutral" tone="neutral" message="neutral" />
      <LoadingNote testID="loading-note" delayMs={0} />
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
