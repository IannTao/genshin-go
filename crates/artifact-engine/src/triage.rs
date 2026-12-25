//! Rule-based artifact triage with decoupled quality and supply/demand stages.
//!
//! Quality assessment scores every artifact against each enabled build target
//! whose main-stat preference accepts the artifact slot and stat. The best
//! target wins by normalized score, then weighted rolls, then target priority.
//! Main-stat acceptance is a hard filter: an artifact that no target accepts
//! can only stay in the inventory through a protection rule.
//!
//! Supply/demand handling is intentionally separate from quality scoring:
//!
//! - high-quality artifacts (`>= 60`) are always retained;
//! - usable artifacts (`40..60`) are retained only up to a small per-target,
//!   per-slot quota, while surplus usable pieces become crafting material;
//! - when a target slot has no retained artifact at all, the best remaining
//!   candidate is kept as a supply guarantee, even below the usable threshold.
//!
//! Protection settings run before quality assessment and place matching
//! artifacts in the protected category. The lock-state rules then translate
//! the final keep/material conclusion into one of the five player-facing
//! categories, and every result carries a Chinese rule chain tracing the
//! protected rule, target score, supply rule and lock state that produced it.

use std::collections::BTreeMap;

use genshin_data::keys::{ArtifactSetKey, CharacterKey, SlotKey, StatKey};
use serde::{Deserialize, Serialize};

use crate::{
    builds::{ArtifactCatalog, BuildTarget},
    config::TriageSettings,
    error::EngineError,
    model::{Artifact, ArtifactId},
    scoring::ScoringEngine,
    templates::builtin_templates,
};

/// Minimum normalized score for an artifact to be retained by quality alone.
pub const HIGH_QUALITY_SCORE: f64 = 60.0;

/// Minimum normalized score for an artifact to be usable at all.
pub const USABLE_QUALITY_SCORE: f64 = 40.0;

/// Retained usable artifacts allowed per target and slot (one equipped slot
/// plus one spare).
pub const SLOT_KEEP_QUOTA: usize = 2;

const EPSILON: f64 = 1e-9;

/// Final player-facing triage suggestion for one artifact.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TriageCategory {
    /// Keep the artifact; it is already locked when required.
    Keep,
    /// Keep the artifact and lock it in the game.
    SuggestLock,
    /// The artifact is material but currently locked; unlock it.
    SuggestUnlock,
    /// The artifact is unlocked and safe to use as enhancement material.
    Material,
    /// Protected by the configured four-star, equipped, or high-level rule.
    Protected,
}

impl TriageCategory {
    /// Returns every category in display order.
    pub const ALL: &'static [Self] = &[
        Self::Keep,
        Self::SuggestLock,
        Self::SuggestUnlock,
        Self::Material,
        Self::Protected,
    ];

    /// Returns the stable bridge key for this category.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Keep => "keep",
            Self::SuggestLock => "suggestLock",
            Self::SuggestUnlock => "suggestUnlock",
            Self::Material => "material",
            Self::Protected => "protected",
        }
    }

    /// Returns the Simplified Chinese player-facing label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Keep => "保留",
            Self::SuggestLock => "建议加锁",
            Self::SuggestUnlock => "建议解锁",
            Self::Material => "可作素材",
            Self::Protected => "保护区",
        }
    }
}

/// Rule-chain stage a triage rule came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TriageRuleKind {
    /// Protection switch or threshold matched.
    Protection,
    /// Main-stat hard filter and quality score result.
    Quality,
    /// Supply quota or surplus decision.
    SupplyDemand,
    /// Supply guarantee for an uncovered target slot.
    SupplyGuarantee,
    /// Current lock-state alignment with the final decision.
    LockState,
}

/// One traceable step in an artifact's Chinese triage rule chain.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriageRule {
    /// Rule stage for UI grouping and tests.
    pub kind: TriageRuleKind,
    /// Chinese explanation of the matched rule and its source.
    pub text: String,
}

/// Character and artifact-set display names used in rule text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriageLabels {
    characters: BTreeMap<CharacterKey, String>,
    sets: BTreeMap<ArtifactSetKey, String>,
}

impl Default for TriageLabels {
    fn default() -> Self {
        let mut labels = Self {
            characters: BTreeMap::new(),
            sets: BTreeMap::new(),
        };
        for (key, name) in BUILTIN_CHARACTER_NAMES {
            if let Ok(key) = CharacterKey::from_key(key) {
                labels.characters.insert(key, (*name).to_owned());
            }
        }
        for (key, name) in BUILTIN_SET_NAMES {
            if let Ok(key) = ArtifactSetKey::from_key(key) {
                labels.sets.insert(key, (*name).to_owned());
            }
        }
        labels
    }
}

const BUILTIN_CHARACTER_NAMES: &[(&str, &str)] = &[
    ("HuTao", "胡桃"),
    ("RaidenShogun", "雷电将军"),
    ("Neuvillette", "那维莱特"),
    ("Arlecchino", "阿蕾奇诺"),
    ("Xingqiu", "行秋"),
    ("Yelan", "夜兰"),
    ("Nahida", "纳西妲"),
    ("KaedeharaKazuha", "枫原万叶"),
    ("Bennett", "班尼特"),
    ("Furina", "芙宁娜"),
    ("SangonomiyaKokomi", "珊瑚宫心海"),
    ("Nilou", "妮露"),
    ("Zhongli", "钟离"),
    ("Traveler", "旅行者"),
];

const BUILTIN_SET_NAMES: &[(&str, &str)] = &[
    ("CrimsonWitchOfFlames", "炽烈的炎之魔女"),
    ("EmblemOfSeveredFate", "绝缘之旗印"),
    ("MarechausseeHunter", "逐影猎人"),
    ("FragmentOfHarmonicWhimsy", "谐律异想断章"),
    ("DeepwoodMemories", "深林的记忆"),
    ("ViridescentVenerer", "翠绿之影"),
    ("NoblesseOblige", "昔日宗室之仪"),
    ("GoldenTroupe", "黄金剧团"),
    ("OceanHuedClam", "海染砗磲"),
    ("TenacityOfTheMillelith", "千岩牢固"),
    ("VourukashasGlow", "花海甘露之光"),
];

impl TriageLabels {
    /// Creates an empty label map that falls back to raw keys.
    pub fn empty() -> Self {
        Self {
            characters: BTreeMap::new(),
            sets: BTreeMap::new(),
        }
    }

    /// Returns the label set with a character display name inserted.
    #[must_use]
    pub fn with_character(mut self, key: CharacterKey, name: impl Into<String>) -> Self {
        self.characters.insert(key, name.into());
        self
    }

    /// Returns the label set with an artifact-set display name inserted.
    #[must_use]
    pub fn with_set(mut self, key: ArtifactSetKey, name: impl Into<String>) -> Self {
        self.sets.insert(key, name.into());
        self
    }

    /// Returns the display name for one character key.
    pub fn character_name(&self, key: &CharacterKey) -> String {
        self.characters
            .get(key)
            .cloned()
            .unwrap_or_else(|| key.as_str().to_owned())
    }

    /// Returns the display name for one artifact set.
    pub fn set_name(&self, key: &ArtifactSetKey) -> String {
        self.sets
            .get(key)
            .cloned()
            .unwrap_or_else(|| key.as_str().to_owned())
    }
}

/// Display units for one scored target candidate.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriageScore {
    /// Normalized 0–100 score from [`ScoringEngine`].
    pub normalized_score: f64,
    /// Weighted effective substat rolls.
    pub weighted_rolls: f64,
    /// Main-stat acceptance ratio in `0..=1`.
    pub main_stat_match: f64,
}

/// One artifact's triage conclusion and traceable rule chain.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriageResult {
    /// Artifact content identity.
    pub artifact_id: ArtifactId,
    /// Final player-facing category.
    pub category: TriageCategory,
    /// Best matching target identity when a main stat was accepted.
    pub target_id: Option<String>,
    /// Best matching target character.
    pub character_key: Option<CharacterKey>,
    /// Best matching target purpose.
    pub purpose: Option<String>,
    /// Best candidate score when one exists.
    pub score: Option<TriageScore>,
    /// Ordered Chinese explanation chain.
    pub rules: Vec<TriageRule>,
}

/// Counts of triage categories across one evaluated inventory.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriageSummary {
    /// Total artifacts evaluated.
    pub total: usize,
    /// Artifacts already locked and retained.
    pub keep: usize,
    /// Unlocked artifacts that should be locked.
    pub suggest_lock: usize,
    /// Locked artifacts that can be used as material.
    pub suggest_unlock: usize,
    /// Unlocked artifacts that can be used as material.
    pub material: usize,
    /// Artifacts protected by configured settings.
    pub protected: usize,
}

impl TriageSummary {
    /// Returns the count for one category.
    pub const fn count(&self, category: TriageCategory) -> usize {
        match category {
            TriageCategory::Keep => self.keep,
            TriageCategory::SuggestLock => self.suggest_lock,
            TriageCategory::SuggestUnlock => self.suggest_unlock,
            TriageCategory::Material => self.material,
            TriageCategory::Protected => self.protected,
        }
    }

    fn add(&mut self, category: TriageCategory) {
        self.total = self.total.saturating_add(1);
        match category {
            TriageCategory::Keep => self.keep = self.keep.saturating_add(1),
            TriageCategory::SuggestLock => self.suggest_lock = self.suggest_lock.saturating_add(1),
            TriageCategory::SuggestUnlock => {
                self.suggest_unlock = self.suggest_unlock.saturating_add(1);
            }
            TriageCategory::Material => self.material = self.material.saturating_add(1),
            TriageCategory::Protected => self.protected = self.protected.saturating_add(1),
        }
    }
}

/// Triage report in input artifact order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriageReport {
    /// One result per input artifact.
    pub results: Vec<TriageResult>,
    /// Category counts for the whole snapshot.
    pub summary: TriageSummary,
}

/// Precomputed scoring engine plus sorted enabled build targets.
#[derive(Clone, Debug)]
pub struct TriageEngine {
    scoring: ScoringEngine,
    targets: Vec<BuildTarget>,
}

#[derive(Clone, Copy)]
struct BestCandidate {
    artifact_index: usize,
    normalized_score: f64,
    weighted_rolls: f64,
}

#[derive(Clone, Copy)]
enum QualityTier {
    High,
    Usable,
    Weak,
}

#[derive(Clone, Copy)]
struct Candidate {
    target_index: usize,
    score: TriageScore,
    tier: QualityTier,
}

#[derive(Clone, Copy, Default)]
struct ArtifactDecision {
    protected: bool,
    keep: bool,
    guarantee: bool,
    quota_rank: Option<usize>,
}

fn slot_index(slot: SlotKey) -> usize {
    match slot {
        SlotKey::Flower => 0,
        SlotKey::Plume => 1,
        SlotKey::Sands => 2,
        SlotKey::Goblet => 3,
        SlotKey::Circlet => 4,
    }
}

/// Returns the Simplified Chinese label for one artifact slot.
pub const fn slot_label(slot: SlotKey) -> &'static str {
    match slot {
        SlotKey::Flower => "生之花",
        SlotKey::Plume => "死之羽",
        SlotKey::Sands => "时之沙",
        SlotKey::Goblet => "空之杯",
        SlotKey::Circlet => "理之冠",
    }
}

/// Returns the Simplified Chinese label for one stat key.
pub const fn stat_label(stat: StatKey) -> &'static str {
    match stat {
        StatKey::Hp => "生命值",
        StatKey::HpPercent => "生命值百分比",
        StatKey::Atk => "攻击力",
        StatKey::AtkPercent => "攻击力百分比",
        StatKey::Def => "防御力",
        StatKey::DefPercent => "防御力百分比",
        StatKey::ElementalMastery => "元素精通",
        StatKey::EnergyRecharge => "元素充能效率",
        StatKey::CritRate => "暴击率",
        StatKey::CritDamage => "暴击伤害",
        StatKey::HealingBonus => "治疗加成",
        StatKey::PhysicalDamageBonus => "物理伤害加成",
        StatKey::AnemoDamageBonus => "风元素伤害加成",
        StatKey::GeoDamageBonus => "岩元素伤害加成",
        StatKey::ElectroDamageBonus => "雷元素伤害加成",
        StatKey::HydroDamageBonus => "水元素伤害加成",
        StatKey::PyroDamageBonus => "火元素伤害加成",
        StatKey::CryoDamageBonus => "冰元素伤害加成",
        StatKey::DendroDamageBonus => "草元素伤害加成",
    }
}

/// Returns a Chinese label for a built-in purpose slug, or the original text.
pub fn purpose_label(purpose: &str) -> String {
    match purpose {
        "main-dps" => "主C".to_owned(),
        "sub-dps" => "副C".to_owned(),
        "support" => "辅助".to_owned(),
        "healer" => "治疗".to_owned(),
        "shielder" => "护盾".to_owned(),
        other => other.to_owned(),
    }
}

impl TriageEngine {
    /// Validates and orders enabled build targets by priority then identity.
    pub fn new(scoring: ScoringEngine, mut targets: Vec<BuildTarget>) -> Result<Self, EngineError> {
        for target in &targets {
            target.validate()?;
        }
        targets.sort_by(|left, right| {
            left.priority
                .cmp(&right.priority)
                .then_with(|| left.target_id.cmp(&right.target_id))
        });
        Ok(Self { scoring, targets })
    }

    /// Builds an engine from catalog built-in default targets.
    pub fn from_defaults<C: ArtifactCatalog>(
        scoring: ScoringEngine,
        catalog: &C,
    ) -> Result<Self, EngineError> {
        let targets = builtin_templates(catalog)?;
        Self::new(scoring, targets)
    }

    /// Uses saved targets when present, otherwise falls back to built-in defaults.
    pub fn from_targets_or_defaults<C: ArtifactCatalog>(
        scoring: ScoringEngine,
        catalog: &C,
        targets: &[BuildTarget],
    ) -> Result<Self, EngineError> {
        if targets.is_empty() {
            Self::from_defaults(scoring, catalog)
        } else {
            Self::new(scoring, targets.to_vec())
        }
    }

    /// Returns the ordered build targets used by this engine.
    pub fn targets(&self) -> &[BuildTarget] {
        &self.targets
    }

    /// Evaluates every artifact and builds its category and Chinese rule chain.
    #[expect(
        clippy::too_many_lines,
        reason = "triage stages keep quality scoring, quota assignment, supply guarantee and rule projection together"
    )]
    pub fn evaluate(
        &self,
        artifacts: &[Artifact],
        settings: &TriageSettings,
        labels: &TriageLabels,
    ) -> Result<TriageReport, EngineError> {
        settings.validate()?;
        let target_count = self.targets.len();
        let mut best_candidates: Vec<Option<Candidate>> = vec![None; artifacts.len()];
        let mut best_for_target_slot: Vec<[Option<BestCandidate>; 5]> =
            vec![[None; 5]; target_count];
        for (artifact_index, artifact) in artifacts.iter().enumerate() {
            artifact.validate()?;
            for (target_index, target) in self.targets.iter().enumerate() {
                if target.main_stat_weight(artifact.slot, artifact.main_stat) == 0 {
                    continue;
                }
                let raw = self.scoring.score_artifact(artifact, target)?;
                let tier = if raw.normalized_score + EPSILON >= HIGH_QUALITY_SCORE {
                    QualityTier::High
                } else if raw.normalized_score + EPSILON >= USABLE_QUALITY_SCORE {
                    QualityTier::Usable
                } else {
                    QualityTier::Weak
                };
                let candidate = Candidate {
                    target_index,
                    score: TriageScore {
                        normalized_score: raw.normalized_score,
                        weighted_rolls: raw.weighted_rolls,
                        main_stat_match: raw.main_stat_match,
                    },
                    tier,
                };
                if replace_best(best_candidates[artifact_index], &candidate) {
                    best_candidates[artifact_index] = Some(candidate);
                }
                let slot_slot = slot_index(artifact.slot);
                if let Some(bucket) = best_for_target_slot.get_mut(target_index)
                    && let Some(slot_bucket) = bucket.get_mut(slot_slot)
                {
                    let proposed = BestCandidate {
                        artifact_index,
                        normalized_score: candidate.score.normalized_score,
                        weighted_rolls: candidate.score.weighted_rolls,
                    };
                    if better_best(*slot_bucket, proposed) {
                        *slot_bucket = Some(proposed);
                    }
                }
            }
        }

        let mut decisions = vec![ArtifactDecision::default(); artifacts.len()];
        let mut quota_buckets: Vec<[Vec<(usize, f64, f64)>; 5]> = (0..target_count)
            .map(|_| std::array::from_fn(|_| Vec::new()))
            .collect();
        for (artifact_index, artifact) in artifacts.iter().enumerate() {
            let protected = protection_rules(artifact, *settings, labels);
            if !protected.is_empty() {
                decisions[artifact_index].protected = true;
                decisions[artifact_index].keep = true;
                continue;
            }
            let Some(candidate) = best_candidates[artifact_index] else {
                continue;
            };
            let decision = &mut decisions[artifact_index];
            match candidate.tier {
                QualityTier::High => {
                    decision.keep = true;
                }
                QualityTier::Usable => {
                    if let Some(bucket) = quota_buckets.get_mut(candidate.target_index)
                        && let Some(slot_entries) = bucket.get_mut(slot_index(artifact.slot))
                    {
                        slot_entries.push((
                            artifact_index,
                            candidate.score.normalized_score,
                            candidate.score.weighted_rolls,
                        ));
                    }
                }
                QualityTier::Weak => {}
            }
        }
        for bucket in &mut quota_buckets {
            for entries in bucket {
                entries.sort_by(|left, right| {
                    right
                        .1
                        .total_cmp(&left.1)
                        .then_with(|| right.2.total_cmp(&left.2))
                        .then_with(|| left.0.cmp(&right.0))
                });
                for (rank, (artifact_index, _, _)) in entries.iter().enumerate() {
                    if let Some(decision) = decisions.get_mut(*artifact_index) {
                        if rank < SLOT_KEEP_QUOTA {
                            decision.keep = true;
                        }
                        decision.quota_rank = Some(rank);
                    }
                }
            }
        }

        let mut covered: Vec<[bool; 5]> = vec![[false; 5]; target_count];
        for (artifact_index, artifact) in artifacts.iter().enumerate() {
            if decisions[artifact_index].keep {
                mark_coverage(&self.targets, artifact, &mut covered);
            }
        }
        for (target_index, target) in self.targets.iter().enumerate() {
            for slot in SlotKey::ALL {
                let slot_slot = slot_index(*slot);
                let is_covered = covered
                    .get(target_index)
                    .and_then(|slots| slots.get(slot_slot))
                    .copied()
                    .unwrap_or(false);
                if is_covered {
                    continue;
                }
                let Some(candidate) = best_for_target_slot
                    .get(target_index)
                    .and_then(|slots| slots.get(slot_slot))
                    .copied()
                    .flatten()
                else {
                    continue;
                };
                let artifact_index = candidate.artifact_index;
                let Some(artifact) = artifacts.get(artifact_index) else {
                    continue;
                };
                let decision = &mut decisions[artifact_index];
                if decision.protected || decision.keep {
                    continue;
                }
                if target.main_stat_weight(artifact.slot, artifact.main_stat) == 0 {
                    continue;
                }
                decision.keep = true;
                decision.guarantee = true;
                if let Some(slots) = covered.get_mut(target_index) {
                    slots[slot_slot] = true;
                }
                mark_coverage(&self.targets, artifact, &mut covered);
            }
        }

        let mut results = Vec::with_capacity(artifacts.len());
        let mut summary = TriageSummary::default();
        for (artifact_index, artifact) in artifacts.iter().enumerate() {
            let decision = decisions[artifact_index];
            let candidate = best_candidates[artifact_index];
            let protected_rules = protection_rules(artifact, *settings, labels);
            let mut rules = Vec::new();
            let category = if decision.protected {
                for text in protected_rules {
                    rules.push(TriageRule {
                        kind: TriageRuleKind::Protection,
                        text,
                    });
                }
                TriageCategory::Protected
            } else {
                build_decision_rules(
                    artifact,
                    decision,
                    candidate,
                    &self.targets,
                    labels,
                    &mut rules,
                );
                category_from_lock(artifact.locked, decision.keep)
            };
            summary.add(category);
            let candidate_meta = candidate.and_then(|candidate| {
                self.targets.get(candidate.target_index).map(|target| {
                    (
                        target.target_id.clone(),
                        target.character_key.clone(),
                        target.purpose.clone(),
                        candidate.score,
                    )
                })
            });
            let (target_id, character_key, purpose, score) = match candidate_meta {
                Some((target_id, character_key, purpose, score)) => (
                    Some(target_id),
                    Some(character_key),
                    Some(purpose),
                    Some(score),
                ),
                None => (None, None, None, None),
            };
            results.push(TriageResult {
                artifact_id: artifact.id.clone(),
                category,
                target_id,
                character_key,
                purpose,
                score,
                rules,
            });
        }
        Ok(TriageReport { results, summary })
    }
}

fn category_from_lock(locked: bool, keep: bool) -> TriageCategory {
    match (keep, locked) {
        (true, true) => TriageCategory::Keep,
        (true, false) => TriageCategory::SuggestLock,
        (false, true) => TriageCategory::SuggestUnlock,
        (false, false) => TriageCategory::Material,
    }
}

fn replace_best(current: Option<Candidate>, proposed: &Candidate) -> bool {
    match current {
        None => true,
        Some(current) => {
            if proposed.score.normalized_score > current.score.normalized_score + EPSILON {
                true
            } else if (proposed.score.normalized_score - current.score.normalized_score).abs()
                <= EPSILON
            {
                proposed.score.weighted_rolls > current.score.weighted_rolls + EPSILON
                    || ((proposed.score.weighted_rolls - current.score.weighted_rolls).abs()
                        <= EPSILON
                        && proposed.target_index < current.target_index)
            } else {
                false
            }
        }
    }
}

fn better_best(current: Option<BestCandidate>, proposed: BestCandidate) -> bool {
    match current {
        None => true,
        Some(current) => {
            if proposed.normalized_score > current.normalized_score + EPSILON {
                true
            } else if (proposed.normalized_score - current.normalized_score).abs() <= EPSILON {
                proposed.weighted_rolls > current.weighted_rolls + EPSILON
                    || ((proposed.weighted_rolls - current.weighted_rolls).abs() <= EPSILON
                        && proposed.artifact_index < current.artifact_index)
            } else {
                false
            }
        }
    }
}

fn mark_coverage(targets: &[BuildTarget], artifact: &Artifact, covered: &mut [[bool; 5]]) {
    let slot = slot_index(artifact.slot);
    for (target_index, target) in targets.iter().enumerate() {
        if target.main_stat_weight(artifact.slot, artifact.main_stat) == 0 {
            continue;
        }
        if let Some(slots) = covered.get_mut(target_index)
            && let Some(occupied) = slots.get_mut(slot)
        {
            *occupied = true;
        }
    }
}

fn protection_rules(
    artifact: &Artifact,
    settings: TriageSettings,
    labels: &TriageLabels,
) -> Vec<String> {
    let mut rules = Vec::new();
    if settings.protect_four_star && artifact.rarity == 4 {
        rules.push(format!("保护区：四星保护（{} 星圣遗物）", artifact.rarity));
    }
    if settings.protect_equipped
        && let Some(owner) = &artifact.location
    {
        rules.push(format!(
            "保护区：已装备保护（装备于 {}）",
            labels.character_name(owner)
        ));
    }
    if settings.protect_high_level && artifact.level >= settings.high_level_min {
        rules.push(format!(
            "保护区：高等级保护（+{} 达到 +{} 阈值）",
            artifact.level, settings.high_level_min
        ));
    }
    rules
}

fn target_label(target: &BuildTarget, labels: &TriageLabels) -> String {
    format!(
        "{}·{}",
        labels.character_name(&target.character_key),
        purpose_label(&target.purpose)
    )
}

fn build_decision_rules(
    artifact: &Artifact,
    decision: ArtifactDecision,
    candidate: Option<Candidate>,
    targets: &[BuildTarget],
    labels: &TriageLabels,
    rules: &mut Vec<TriageRule>,
) {
    let slot = slot_label(artifact.slot);
    let Some(candidate) = candidate else {
        rules.push(TriageRule {
            kind: TriageRuleKind::Quality,
            text: format!(
                "质量评估：主词条「{}」未被任何启用的配装目标接受（主词条硬筛选）",
                stat_label(artifact.main_stat)
            ),
        });
        push_lock_rule(artifact.locked, false, rules);
        return;
    };
    let Some(target) = targets.get(candidate.target_index) else {
        return;
    };
    let label = target_label(target, labels);
    rules.push(TriageRule {
        kind: TriageRuleKind::Quality,
        text: format!(
            "质量评估：为 {} 评分 {:.1}（有效词条 {:.2}，主词条匹配 {:.0}%）",
            label,
            candidate.score.normalized_score,
            candidate.score.weighted_rolls,
            candidate.score.main_stat_match * 100.0
        ),
    });
    let tier_text = match candidate.tier {
        QualityTier::High => {
            format!("质量评估：评分达到高保留阈值 {HIGH_QUALITY_SCORE:.1}，属于高品质")
        }
        QualityTier::Usable => {
            format!("质量评估：评分达到可用阈值 {USABLE_QUALITY_SCORE:.1}，属于可用品质")
        }
        QualityTier::Weak => {
            format!("质量评估：评分低于可用阈值 {USABLE_QUALITY_SCORE:.1}，未达保留品质")
        }
    };
    rules.push(TriageRule {
        kind: TriageRuleKind::Quality,
        text: tier_text,
    });
    if decision.guarantee {
        rules.push(TriageRule {
            kind: TriageRuleKind::SupplyGuarantee,
            text: format!("供需保底：{label} 的 {slot} 尚无合格圣遗物，保留当前最佳候选"),
        });
    } else {
        match (candidate.tier, decision.keep) {
            (QualityTier::High, _) => rules.push(TriageRule {
                kind: TriageRuleKind::SupplyDemand,
                text: "供需配额：高品质圣遗物不受部位配额限制，直接保留".to_owned(),
            }),
            (QualityTier::Usable, true) => {
                let rank = decision.quota_rank.unwrap_or(0).saturating_add(1);
                rules.push(TriageRule {
                    kind: TriageRuleKind::SupplyDemand,
                    text: format!(
                        "供需配额：{label} 的 {slot} 配额内保留（第 {rank} / {SLOT_KEEP_QUOTA} 件）"
                    ),
                });
            }
            (QualityTier::Usable, false) => rules.push(TriageRule {
                kind: TriageRuleKind::SupplyDemand,
                text: format!(
                    "供需配额：{label} 的 {slot} 已有 {SLOT_KEEP_QUOTA} 件更优可用圣遗物，此件超出配额，降级为素材"
                ),
            }),
            (QualityTier::Weak, true) => rules.push(TriageRule {
                kind: TriageRuleKind::SupplyGuarantee,
                text: format!("供需保底：{label} 的 {slot} 尚无合格圣遗物，保留当前最佳候选"),
            }),
            (QualityTier::Weak, false) => rules.push(TriageRule {
                kind: TriageRuleKind::SupplyDemand,
                text: format!("供需配额：未进入 {label} 的 {slot} 保底位，可作为素材"),
            }),
        }
    }
    push_lock_rule(artifact.locked, decision.keep, rules);
}

fn push_lock_rule(locked: bool, keep: bool, rules: &mut Vec<TriageRule>) {
    let text = match (keep, locked) {
        (true, true) => "加锁状态：当前已锁定，与保留结论一致",
        (true, false) => "加锁状态：当前未锁定，建议加锁",
        (false, true) => "加锁状态：当前已锁定但结论为素材，建议解锁",
        (false, false) => "加锁状态：当前未锁定，可作为素材",
    };
    rules.push(TriageRule {
        kind: TriageRuleKind::LockState,
        text: text.to_owned(),
    });
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "fixture setup and multi-case triage assertions fail fast with their context"
)]
mod tests {
    use std::collections::BTreeMap;
    use std::time::Instant;

    use genshin_data::{
        entities::Element,
        keys::{ArtifactSetKey, CharacterKey, SlotKey, StatKey},
    };

    use super::*;
    use crate::{
        builds::SetEffects,
        test_support::{artifact, crit_target, substat},
    };

    struct FakeCatalog {
        characters: Vec<CharacterKey>,
        sets: BTreeMap<ArtifactSetKey, SetEffects>,
    }

    impl ArtifactCatalog for FakeCatalog {
        fn has_character(&self, key: &CharacterKey) -> bool {
            self.characters.contains(key)
        }

        fn character_element(&self, _key: &CharacterKey) -> Option<Element> {
            None
        }

        fn set_effects(&self, key: &ArtifactSetKey) -> Option<SetEffects> {
            self.sets.get(key).copied()
        }
    }

    fn builtin_catalog() -> FakeCatalog {
        let mut catalog = FakeCatalog {
            characters: Vec::new(),
            sets: BTreeMap::new(),
        };
        for name in [
            "HuTao",
            "RaidenShogun",
            "Neuvillette",
            "Arlecchino",
            "Xingqiu",
            "Yelan",
            "Nahida",
            "KaedeharaKazuha",
            "Bennett",
            "Furina",
            "SangonomiyaKokomi",
            "Nilou",
            "Zhongli",
        ] {
            catalog
                .characters
                .push(CharacterKey::from_key(name).expect("character fixture"));
        }
        for name in [
            "CrimsonWitchOfFlames",
            "EmblemOfSeveredFate",
            "MarechausseeHunter",
            "FragmentOfHarmonicWhimsy",
            "DeepwoodMemories",
            "ViridescentVenerer",
            "NoblesseOblige",
            "GoldenTroupe",
            "OceanHuedClam",
            "TenacityOfTheMillelith",
            "VourukashasGlow",
        ] {
            catalog.sets.insert(
                ArtifactSetKey::from_key(name).expect("set fixture"),
                SetEffects {
                    two_piece: true,
                    four_piece: true,
                },
            );
        }
        catalog
    }

    fn relaxed_settings() -> TriageSettings {
        TriageSettings {
            protect_four_star: false,
            protect_high_level: false,
            high_level_min: 20,
            protect_equipped: false,
        }
    }

    fn flower(id: &str, crit_value: f64, rolls: &[f64], locked: bool) -> Artifact {
        let mut artifact = artifact(
            id,
            "GladiatorsFinale",
            SlotKey::Flower,
            5,
            20,
            StatKey::Hp,
            vec![substat("critRate_", crit_value, rolls)],
        );
        artifact.locked = locked;
        artifact
    }

    #[test]
    fn quality_and_supply_quota_are_decoupled_and_rules_are_traceable() {
        let engine = TriageEngine::new(
            ScoringEngine::baseline().expect("engine"),
            vec![crit_target("crit")],
        )
        .expect("triage engine");
        let artifacts = vec![
            flower("high", 15.6, &[3.9, 3.9, 3.9, 3.9], false),
            flower("usable-top-locked", 7.8, &[3.9, 3.9], true),
            flower("usable-top-open", 7.6, &[3.9, 3.7], false),
            flower("usable-overflow-locked", 7.0, &[3.9, 3.1], true),
            flower("usable-overflow-open", 6.8, &[3.9, 2.9], false),
        ];
        let report = engine
            .evaluate(&artifacts, &relaxed_settings(), &TriageLabels::default())
            .expect("triage report");
        assert_eq!(report.results.len(), 5);
        let categories: Vec<TriageCategory> =
            report.results.iter().map(|item| item.category).collect();
        assert_eq!(
            categories,
            [
                TriageCategory::SuggestLock,
                TriageCategory::Keep,
                TriageCategory::SuggestLock,
                TriageCategory::SuggestUnlock,
                TriageCategory::Material,
            ]
        );
        assert_eq!(report.summary.total, 5);
        assert_eq!(report.summary.keep, 1);
        assert_eq!(report.summary.suggest_lock, 2);
        assert_eq!(report.summary.suggest_unlock, 1);
        assert_eq!(report.summary.material, 1);

        let high = report.results.first().expect("high result");
        assert!(
            high.rules
                .iter()
                .any(|rule| rule.kind == TriageRuleKind::SupplyDemand
                    && rule.text.contains("高品质"))
        );
        let overflow = report.results.get(3).expect("overflow result");
        assert!(overflow.rules.iter().any(
            |rule| rule.kind == TriageRuleKind::SupplyDemand && rule.text.contains("超出配额")
        ));
        assert!(
            overflow.rules.iter().any(
                |rule| rule.kind == TriageRuleKind::LockState && rule.text.contains("建议解锁")
            )
        );
        assert!(report.results.iter().all(|result| {
            result.target_id.as_deref() == Some("crit")
                && result
                    .rules
                    .iter()
                    .any(|rule| rule.text.contains("胡桃·主C"))
        }));
        let labels = TriageLabels::default();
        assert_eq!(
            labels.character_name(&CharacterKey::from_key("HuTao").expect("key")),
            "胡桃"
        );
    }

    #[test]
    fn protection_switches_override_quality_and_can_be_toggled() {
        let engine = TriageEngine::new(
            ScoringEngine::baseline().expect("engine"),
            vec![crit_target("crit")],
        )
        .expect("triage engine");
        let mut four_star = flower("four", 3.1, &[3.1], false);
        four_star.rarity = 4;
        four_star.level = 0;
        let mut equipped = flower("equipped", 0.0, &[], false);
        equipped.substats.clear();
        equipped.level = 0;
        equipped.location = Some(CharacterKey::from_key("HuTao").expect("key"));
        let mut high_level = flower("high-level", 0.0, &[], true);
        high_level.level = 16;
        let mut low_level = flower("low-level", 0.0, &[], false);
        low_level.level = 0;

        let defaults = TriageSettings::default();
        let report = engine
            .evaluate(
                &[
                    four_star.clone(),
                    equipped.clone(),
                    high_level.clone(),
                    low_level.clone(),
                ],
                &defaults,
                &TriageLabels::default(),
            )
            .expect("default report");
        assert_eq!(
            report
                .results
                .iter()
                .map(|item| item.category)
                .collect::<Vec<_>>(),
            [
                TriageCategory::Protected,
                TriageCategory::Protected,
                TriageCategory::Protected,
                TriageCategory::Material,
            ]
        );
        assert!(report.results[0].rules[0].text.contains("四星保护"));
        assert!(report.results[1].rules[0].text.contains("已装备保护"));
        assert!(report.results[1].rules[0].text.contains("胡桃"));
        assert!(report.results[2].rules[0].text.contains("高等级保护"));

        let threshold = TriageSettings {
            high_level_min: 20,
            ..defaults
        };
        let report = engine
            .evaluate(
                &[four_star, equipped, high_level, low_level],
                &threshold,
                &TriageLabels::default(),
            )
            .expect("threshold report");
        assert_eq!(report.results[2].category, TriageCategory::SuggestUnlock);
        assert!(
            report.results[2]
                .rules
                .iter()
                .any(|rule| rule.text.contains("建议解锁"))
        );

        let off = relaxed_settings();
        let report = engine
            .evaluate(
                &[
                    flower("four-open", 0.0, &[], false),
                    flower("equipped-open", 0.0, &[], false),
                ],
                &off,
                &TriageLabels::default(),
            )
            .expect("unprotected report");
        assert_eq!(report.results[0].category, TriageCategory::SuggestLock);
        assert_eq!(report.results[1].category, TriageCategory::Material);
        assert!(
            report
                .results
                .iter()
                .all(|item| item.category != TriageCategory::Protected)
        );
    }

    #[test]
    fn main_stat_hard_filter_rejects_unaccepted_artifacts() {
        let engine = TriageEngine::new(
            ScoringEngine::baseline().expect("engine"),
            vec![crit_target("crit")],
        )
        .expect("triage engine");
        let mut wrong = artifact(
            "wrong-goblet",
            "GladiatorsFinale",
            SlotKey::Goblet,
            5,
            20,
            StatKey::HydroDamageBonus,
            vec![substat("critRate_", 15.6, &[3.9, 3.9, 3.9, 3.9])],
        );
        wrong.locked = true;
        let report = engine
            .evaluate(&[wrong], &relaxed_settings(), &TriageLabels::default())
            .expect("report");
        let result = report.results.first().expect("result");
        assert_eq!(result.category, TriageCategory::SuggestUnlock);
        assert_eq!(result.target_id, None);
        assert_eq!(result.score, None);
        assert!(
            result
                .rules
                .iter()
                .any(|rule| rule.kind == TriageRuleKind::Quality
                    && rule.text.contains("主词条硬筛选")
                    && rule.text.contains("水元素伤害加成"))
        );
        assert!(
            report.results[0]
                .rules
                .iter()
                .any(|rule| rule.text.contains("建议解锁"))
        );
    }

    #[test]
    fn supply_guarantee_retains_best_weak_candidate_for_an_empty_slot() {
        let engine = TriageEngine::new(
            ScoringEngine::baseline().expect("engine"),
            vec![crit_target("crit")],
        )
        .expect("triage engine");
        let first = artifact(
            "weak-best",
            "GladiatorsFinale",
            SlotKey::Goblet,
            5,
            0,
            StatKey::PyroDamageBonus,
            vec![substat("atk", 19.0, &[19.0])],
        );
        let second = artifact(
            "weak-worse",
            "GladiatorsFinale",
            SlotKey::Goblet,
            5,
            0,
            StatKey::PyroDamageBonus,
            vec![substat("def", 23.0, &[23.0])],
        );
        let report = engine
            .evaluate(
                &[first, second],
                &relaxed_settings(),
                &TriageLabels::default(),
            )
            .expect("report");
        assert_eq!(report.results[0].category, TriageCategory::SuggestLock);
        assert_eq!(report.results[1].category, TriageCategory::Material);
        assert!(
            report.results[0]
                .rules
                .iter()
                .any(|rule| rule.kind == TriageRuleKind::SupplyGuarantee
                    && rule.text.contains("供需保底")
                    && rule.text.contains("空之杯"))
        );
        assert!(report.results[1].rules.iter().any(|rule| {
            rule.kind == TriageRuleKind::SupplyDemand && rule.text.contains("未进入")
        }));
    }

    #[test]
    fn from_targets_or_defaults_falls_back_to_builtin_templates() {
        let catalog = builtin_catalog();
        let scoring = ScoringEngine::baseline().expect("engine");
        let engine = TriageEngine::from_targets_or_defaults(scoring.clone(), &catalog, &[])
            .expect("fallback engine");
        let expected = builtin_templates(&catalog).expect("builtin templates");
        assert_eq!(engine.targets().len(), expected.len());
        assert!(engine.targets().len() >= 10);
        assert_eq!(
            engine
                .targets()
                .iter()
                .map(|target| target.priority)
                .collect::<Vec<_>>(),
            {
                let mut priorities: Vec<u32> =
                    expected.iter().map(|target| target.priority).collect();
                priorities.sort_unstable();
                priorities
            }
        );
        let custom =
            TriageEngine::from_targets_or_defaults(scoring, &catalog, &[crit_target("custom")])
                .expect("custom engine");
        assert_eq!(custom.targets().len(), 1);
        assert_eq!(custom.targets()[0].target_id, "custom");
    }

    #[test]
    fn twenty_five_hundred_artifacts_triage_finishes_under_one_second() {
        let catalog = builtin_catalog();
        let engine =
            TriageEngine::from_defaults(ScoringEngine::baseline().expect("engine"), &catalog)
                .expect("engine");
        let sets = [
            "EmblemOfSeveredFate",
            "GoldenTroupe",
            "MarechausseeHunter",
            "CrimsonWitchOfFlames",
            "DeepwoodMemories",
        ];
        let substat_sets = [
            ("critRate_", 3.1, "critDMG_", 6.2),
            ("critRate_", 2.7, "atk_", 4.7),
            ("critDMG_", 7.0, "hp_", 4.7),
            ("eleMas", 18.7, "enerRech_", 5.2),
        ];
        let stats = [
            StatKey::CritRate,
            StatKey::CritDamage,
            StatKey::AtkPercent,
            StatKey::HpPercent,
            StatKey::ElementalMastery,
        ];
        let mut artifacts = Vec::with_capacity(2_500);
        for index in 0..2_500_usize {
            let slot = SlotKey::ALL[index % SlotKey::ALL.len()];
            let main_stat = match slot {
                SlotKey::Flower => StatKey::Hp,
                SlotKey::Plume => StatKey::Atk,
                SlotKey::Sands => {
                    if index % 3 == 0 {
                        StatKey::EnergyRecharge
                    } else {
                        StatKey::AtkPercent
                    }
                }
                SlotKey::Goblet => StatKey::PyroDamageBonus,
                SlotKey::Circlet => stats[index % stats.len()],
            };
            let (first_key, first_value, second_key, second_value) =
                substat_sets[index % substat_sets.len()];
            let rolls = if index % 4 == 0 {
                vec![first_value; 2]
            } else {
                Vec::new()
            };
            let mut item = artifact(
                &format!("perf-{index}"),
                sets[index % sets.len()],
                slot,
                5,
                20,
                main_stat,
                vec![
                    substat(first_key, first_value * 2.0, &rolls),
                    substat(second_key, second_value, &[]),
                ],
            );
            item.location = (index % 9 == 0).then(|| CharacterKey::from_key("HuTao").expect("key"));
            item.locked = index % 2 == 0;
            artifacts.push(item);
        }
        let settings = TriageSettings::default();
        let labels = TriageLabels::default();
        let started = Instant::now();
        let report = engine
            .evaluate(&artifacts, &settings, &labels)
            .expect("evaluation");
        let elapsed = started.elapsed();
        assert_eq!(report.summary.total, 2_500);
        assert_eq!(report.results.len(), 2_500);
        assert!(
            elapsed.as_secs_f64() < 1.0,
            "triage took {:.3}s for 2500 artifacts",
            elapsed.as_secs_f64()
        );
    }
}
