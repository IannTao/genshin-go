//! `ArtifactAnalysis` deep module: bounded revision-keyed artifact triage and
//! enhancement analysis owned by the inventory bridge. Cache ownership and
//! revision semantics follow `docs/architecture/profile-domain.md`.
//!
//! Cache keys include the build-target (`planner`) revision and the
//! encyclopedia pack revision through [`ArtifactRevisionKey`], so changing a
//! saved build target or hot-swapping the data pack automatically misses stale
//! entries. The owning bridges still hold `TriageCache` / `EnhanceCache`
//! handles; the revision key is read from the shared [`crate::role_data`]
//! stamp installed by the runtime, keeping `inventory/bridge.rs` free of
//! revision plumbing.

use std::{collections::VecDeque, mem::size_of};

use artifact_engine::{
    Artifact, BuildTarget, EnhanceAnalysis, EnhanceEngine, TriageEngine, TriageLabels,
    TriageReport, TriageSettings,
    builds::filters::{FilterPlan, merge_filters},
    scoring::ScoringEngine,
};

use crate::role_data::{DataRevision, current_stamp};
use genshin_go_core::local_db::LocalDb;

/// Maximum number of cached `(uid, snapshot_id)` analysis entries.
pub(crate) const MAX_CACHE_ENTRIES: usize = 2;

/// Maximum estimated cache bytes kept resident for artifact analysis.
pub(crate) const MAX_CACHE_BYTES: usize = 8 * 1024 * 1024;

/// Cache key revisions consumed by artifact triage and enhancement analyses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ArtifactRevisionKey {
    /// Saved build-target revision (`RoleDataRevisions::planner`).
    pub(crate) build_target_revision: u64,
    /// Encyclopedia pack revision; also distinguishes absent vs parsed packs.
    pub(crate) data_revision: DataRevision,
}

/// Deep analysis seam for artifact triage and enhancement recommendations.
pub(crate) struct ArtifactAnalysis;

impl ArtifactAnalysis {
    /// Captures the current build-target and data revisions for cache keys.
    pub(crate) fn revision_key() -> ArtifactRevisionKey {
        let stamp = current_stamp();
        ArtifactRevisionKey {
            build_target_revision: stamp.planner,
            data_revision: stamp.data,
        }
    }

    /// Loads one snapshot's artifacts and computes triage plus filter rules.
    pub(crate) fn triage(
        db: &LocalDb,
        uid: &str,
        snapshot_id: i64,
        targets: &[BuildTarget],
        settings: TriageSettings,
        labels: &TriageLabels,
    ) -> Result<AnalysisResult, String> {
        let artifacts = genshin_go_core::artifact::artifacts_from_snapshot(db, uid, snapshot_id)?;
        analyze_artifacts(artifacts, targets, settings, labels)
    }

    /// Loads one snapshot's artifacts and computes enhancement recommendations.
    pub(crate) fn enhance(
        db: &LocalDb,
        uid: &str,
        snapshot_id: i64,
        targets: &[BuildTarget],
    ) -> Result<EnhancementSnapshot, String> {
        let artifacts = genshin_go_core::artifact::artifacts_from_snapshot(db, uid, snapshot_id)?;
        let analysis = analyze_enhance_artifacts(&artifacts, targets)?;
        Ok(EnhancementSnapshot {
            artifacts,
            analysis,
        })
    }
}

/// Fully computed triage and filter data for one snapshot.
pub(crate) struct AnalysisResult {
    pub(crate) artifacts: Vec<Artifact>,
    pub(crate) report: TriageReport,
    pub(crate) filters: FilterPlan,
}

/// One cached snapshot analysis keyed by `(uid, snapshot_id, settings, revisions)`.
pub(crate) struct CachedAnalysis {
    pub(crate) uid: String,
    pub(crate) snapshot_id: i64,
    pub(crate) settings: TriageSettings,
    pub(crate) artifacts: Vec<Artifact>,
    pub(crate) report: TriageReport,
    pub(crate) filters: FilterPlan,
    pub(crate) estimated_bytes: usize,
}

struct TriageCacheEntry {
    analysis: CachedAnalysis,
    revisions: ArtifactRevisionKey,
}

/// Bounded cache holding at most two snapshot analyses and under 8 MiB
/// estimated resident data, keeping memory well below the 12 MiB baseline.
#[derive(Default)]
pub(crate) struct TriageCache {
    entries: VecDeque<TriageCacheEntry>,
    total_bytes: usize,
}

impl TriageCache {
    /// Returns one cached analysis when key, settings, revisions and snapshot all match.
    pub(crate) fn get(
        &self,
        uid: &str,
        snapshot_id: i64,
        settings: TriageSettings,
    ) -> Option<&CachedAnalysis> {
        let revisions = ArtifactAnalysis::revision_key();
        self.entries
            .iter()
            .find(|entry| {
                entry.analysis.uid == uid
                    && entry.analysis.snapshot_id == snapshot_id
                    && entry.analysis.settings == settings
                    && entry.revisions == revisions
            })
            .map(|entry| &entry.analysis)
    }

    /// Inserts or replaces one `(uid, snapshot_id)` entry and evicts LRU
    /// entries until both the entry and byte bounds hold.
    pub(crate) fn insert(&mut self, analysis: CachedAnalysis) {
        let revisions = ArtifactAnalysis::revision_key();
        self.remove(&analysis.uid, analysis.snapshot_id);
        self.total_bytes = self.total_bytes.saturating_add(analysis.estimated_bytes);
        self.entries.push_front(TriageCacheEntry {
            analysis,
            revisions,
        });
        while self.entries.len() > MAX_CACHE_ENTRIES
            || (self.entries.len() > 1 && self.total_bytes > MAX_CACHE_BYTES)
        {
            let Some(evicted) = self.entries.pop_back() else {
                break;
            };
            self.total_bytes = self
                .total_bytes
                .saturating_sub(evicted.analysis.estimated_bytes);
        }
    }

    /// Removes every cached entry for one snapshot.
    pub(crate) fn remove(&mut self, uid: &str, snapshot_id: i64) {
        let mut removed_bytes = 0_usize;
        self.entries.retain(|entry| {
            let matches = entry.analysis.uid == uid && entry.analysis.snapshot_id == snapshot_id;
            if matches {
                removed_bytes = removed_bytes.saturating_add(entry.analysis.estimated_bytes);
            }
            !matches
        });
        self.total_bytes = self.total_bytes.saturating_sub(removed_bytes);
    }

    /// Returns the number of retained entries (bounded cache introspection).
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }
}

/// Loads one snapshot's artifacts and computes triage plus filter rules.
pub(crate) fn analyze_snapshot(
    db: &LocalDb,
    uid: &str,
    snapshot_id: i64,
    targets: &[BuildTarget],
    settings: TriageSettings,
    labels: &TriageLabels,
) -> Result<AnalysisResult, String> {
    ArtifactAnalysis::triage(db, uid, snapshot_id, targets, settings, labels)
}

/// Fully computed enhancement recommendation data for one snapshot.
pub(crate) struct CachedEnhancement {
    pub(crate) uid: String,
    pub(crate) snapshot_id: i64,
    pub(crate) artifacts: Vec<Artifact>,
    pub(crate) analysis: EnhanceAnalysis,
    pub(crate) estimated_bytes: usize,
}

/// Loaded artifacts paired with their computed enhancement analysis.
pub(crate) struct EnhancementSnapshot {
    pub(crate) artifacts: Vec<Artifact>,
    pub(crate) analysis: EnhanceAnalysis,
}

struct EnhanceCacheEntry {
    analysis: CachedEnhancement,
    revisions: ArtifactRevisionKey,
}

/// Bounded cache holding at most two enhancement analyses and under 8 MiB
/// estimated resident data, keyed by `(uid, snapshot_id, revisions)`.
#[derive(Default)]
pub(crate) struct EnhanceCache {
    entries: VecDeque<EnhanceCacheEntry>,
    total_bytes: usize,
}

impl EnhanceCache {
    /// Returns one cached analysis when UID, snapshot and revisions match.
    pub(crate) fn get(&self, uid: &str, snapshot_id: i64) -> Option<&CachedEnhancement> {
        let revisions = ArtifactAnalysis::revision_key();
        self.entries
            .iter()
            .find(|entry| {
                entry.analysis.uid == uid
                    && entry.analysis.snapshot_id == snapshot_id
                    && entry.revisions == revisions
            })
            .map(|entry| &entry.analysis)
    }

    /// Inserts or replaces one `(uid, snapshot_id)` entry and evicts LRU
    /// entries until both the entry and byte bounds hold.
    pub(crate) fn insert(&mut self, analysis: CachedEnhancement) {
        let revisions = ArtifactAnalysis::revision_key();
        self.remove(&analysis.uid, analysis.snapshot_id);
        self.total_bytes = self.total_bytes.saturating_add(analysis.estimated_bytes);
        self.entries.push_front(EnhanceCacheEntry {
            analysis,
            revisions,
        });
        while self.entries.len() > MAX_CACHE_ENTRIES
            || (self.entries.len() > 1 && self.total_bytes > MAX_CACHE_BYTES)
        {
            let Some(evicted) = self.entries.pop_back() else {
                break;
            };
            self.total_bytes = self
                .total_bytes
                .saturating_sub(evicted.analysis.estimated_bytes);
        }
    }

    /// Removes every cached entry for one snapshot.
    pub(crate) fn remove(&mut self, uid: &str, snapshot_id: i64) {
        let mut removed_bytes = 0_usize;
        self.entries.retain(|entry| {
            let matches = entry.analysis.uid == uid && entry.analysis.snapshot_id == snapshot_id;
            if matches {
                removed_bytes = removed_bytes.saturating_add(entry.analysis.estimated_bytes);
            }
            !matches
        });
        self.total_bytes = self.total_bytes.saturating_sub(removed_bytes);
    }

    /// Returns the number of retained entries (bounded cache introspection).
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }
}

/// Loads one snapshot's artifacts and computes enhancement recommendations.
pub(crate) fn analyze_enhance_snapshot(
    db: &LocalDb,
    uid: &str,
    snapshot_id: i64,
    targets: &[BuildTarget],
) -> Result<EnhancementSnapshot, String> {
    ArtifactAnalysis::enhance(db, uid, snapshot_id, targets)
}

/// Computes enhancement recommendations for already loaded artifacts.
pub(crate) fn analyze_enhance_artifacts(
    artifacts: &[Artifact],
    targets: &[BuildTarget],
) -> Result<EnhanceAnalysis, String> {
    let engine =
        EnhanceEngine::baseline().map_err(|error| format!("无法载入强化预测引擎：{error}"))?;
    engine
        .analyze(artifacts, targets, &std::collections::BTreeSet::new())
        .map_err(|error| format!("无法计算强化推荐：{error}"))
}

/// Estimates resident bytes for one cached enhancement analysis.
pub(crate) fn estimate_enhance_bytes(artifacts: &[Artifact], analysis: &EnhanceAnalysis) -> usize {
    let mut total = artifacts.len().saturating_mul(size_of::<Artifact>() + 160);
    for artifact in artifacts {
        total = total.saturating_add(
            artifact
                .substats
                .len()
                .saturating_add(artifact.unactivated_substats.len())
                .saturating_mul(size_of::<artifact_engine::ArtifactSubstat>() + 24),
        );
    }
    total = total
        .saturating_add(size_of::<EnhanceAnalysis>())
        .saturating_add(
            analysis
                .targets
                .len()
                .saturating_mul(size_of::<artifact_engine::EnhanceTargetSummary>() + 96),
        );
    for candidate in &analysis.candidates {
        total = total
            .saturating_add(size_of::<artifact_engine::EnhanceCandidate>())
            .saturating_add(candidate.artifact_id.as_str().len().saturating_add(120))
            .saturating_add(
                candidate
                    .predictions
                    .len()
                    .saturating_mul(size_of::<artifact_engine::EnhancePrediction>() + 120),
            );
    }
    total
}

/// Computes triage and filter rules for loaded artifacts.
pub(crate) fn analyze_artifacts(
    artifacts: Vec<Artifact>,
    targets: &[BuildTarget],
    settings: TriageSettings,
    labels: &TriageLabels,
) -> Result<AnalysisResult, String> {
    let scoring = ScoringEngine::baseline().map_err(|error| format!("无法载入评分表：{error}"))?;
    let engine = TriageEngine::new(scoring, targets.to_vec())
        .map_err(|error| format!("无法载入配装目标：{error}"))?;
    let report = engine
        .evaluate(&artifacts, &settings, labels)
        .map_err(|error| format!("无法计算整理建议：{error}"))?;
    let filters = merge_filters(targets).map_err(|error| format!("无法合并筛选规则：{error}"))?;
    Ok(AnalysisResult {
        artifacts,
        report,
        filters,
    })
}

/// Estimates resident bytes for a computed snapshot analysis.
pub(crate) fn estimate_bytes(
    artifacts: &[Artifact],
    report: &TriageReport,
    filters: &FilterPlan,
) -> usize {
    let mut total = artifacts.len().saturating_mul(size_of::<Artifact>() + 160);
    for artifact in artifacts {
        total = total.saturating_add(
            artifact
                .substats
                .len()
                .saturating_add(artifact.unactivated_substats.len())
                .saturating_mul(size_of::<artifact_engine::ArtifactSubstat>() + 24),
        );
    }
    total = total.saturating_add(
        report
            .results
            .len()
            .saturating_mul(size_of::<artifact_engine::TriageResult>()),
    );
    for result in &report.results {
        total = total.saturating_add(result.artifact_id.as_str().len());
        for rule in &result.rules {
            total = total.saturating_add(rule.text.len().saturating_add(24));
        }
        if let Some(purpose) = &result.purpose {
            total = total.saturating_add(purpose.len());
        }
    }
    total = total.saturating_add(filters.sets.len().saturating_mul(128));
    for set in &filters.sets {
        for slot in &set.slots {
            total = total.saturating_add(slot.main_stats.len().saturating_mul(8));
            total = total.saturating_add(slot.key_substats.len().saturating_mul(8));
            total = total.saturating_add(
                slot.targets
                    .iter()
                    .map(|target| target.target_id.len().saturating_add(64))
                    .sum::<usize>(),
            );
        }
    }
    total
}

#[cfg(all(test, target_os = "windows"))]
#[expect(
    clippy::expect_used,
    reason = "bounded cache tests use concise fixture assertions"
)]
mod tests {
    use artifact_engine::{
        TriageCategory, TriageReport, TriageResult, TriageRule, TriageRuleKind, TriageSummary,
    };

    use super::*;
    use crate::role_data::{RoleDataChanges, RoleDataRevisions};

    fn report(count: usize) -> TriageReport {
        let mut results = Vec::with_capacity(count);
        for index in 0..count {
            results.push(TriageResult {
                artifact_id: artifact_engine::ArtifactId::new(format!("artifact-{index}"))
                    .expect("artifact id"),
                category: TriageCategory::Material,
                target_id: None,
                character_key: None,
                purpose: None,
                score: None,
                rules: vec![TriageRule {
                    kind: TriageRuleKind::LockState,
                    text: "加锁状态：当前未锁定，可作为素材".into(),
                }],
            });
        }
        TriageReport {
            results,
            summary: TriageSummary {
                total: count,
                material: count,
                ..TriageSummary::default()
            },
        }
    }

    fn entry(uid: &str, snapshot_id: i64, artifact_count: usize) -> CachedAnalysis {
        let artifacts = Vec::new();
        let report = report(artifact_count);
        let filters = FilterPlan {
            sets: Vec::new(),
            target_count: 0,
            clause_count: 0,
        };
        let bytes = estimate_bytes(&artifacts, &report, &filters);
        CachedAnalysis {
            uid: uid.to_owned(),
            snapshot_id,
            settings: TriageSettings::default(),
            artifacts,
            report,
            filters,
            estimated_bytes: bytes,
        }
    }

    #[test]
    fn cache_keeps_recent_entries_and_evicts_by_count_and_bytes() {
        let runtime = nsh_core::element::Runtime::default();
        let _entered = runtime.enter();
        let _revisions = RoleDataRevisions::new();
        let mut cache = TriageCache::default();
        cache.insert(entry("123456789", 1, 10));
        cache.insert(entry("123456789", 2, 10));
        assert_eq!(cache.len(), 2);
        assert!(
            cache
                .get("123456789", 1, TriageSettings::default())
                .is_some()
        );
        assert!(
            cache
                .get("123456789", 9, TriageSettings::default())
                .is_none()
        );

        cache.insert(entry("123456789", 3, 10));
        assert_eq!(cache.len(), 2);
        assert!(
            cache
                .get("123456789", 1, TriageSettings::default())
                .is_none()
        );
        assert!(
            cache
                .get("123456789", 2, TriageSettings::default())
                .is_some()
        );
        assert!(
            cache
                .get("123456789", 3, TriageSettings::default())
                .is_some()
        );

        let other_settings = TriageSettings {
            protect_four_star: false,
            ..TriageSettings::default()
        };
        assert!(cache.get("123456789", 3, other_settings).is_none());
        cache.remove("123456789", 3);
        assert_eq!(cache.len(), 1);
        assert!(cache.total_bytes > 0);
    }

    #[test]
    fn enhance_cache_keeps_recent_entries_and_evicts_by_count_and_bytes() {
        fn entry(uid: &str, snapshot_id: i64, bytes: usize) -> CachedEnhancement {
            CachedEnhancement {
                uid: uid.to_owned(),
                snapshot_id,
                artifacts: Vec::new(),
                analysis: artifact_engine::EnhanceAnalysis {
                    cancelled: false,
                    targets: Vec::new(),
                    candidates: Vec::new(),
                    excluded_count: 0,
                    total_candidates: 0,
                },
                estimated_bytes: bytes,
            }
        }
        let runtime = nsh_core::element::Runtime::default();
        let _entered = runtime.enter();
        let _revisions = RoleDataRevisions::new();
        let mut cache = EnhanceCache::default();
        cache.insert(entry("123456789", 1, 1024));
        cache.insert(entry("123456789", 2, 1024));
        assert_eq!(cache.len(), 2);
        assert!(cache.get("123456789", 1).is_some());
        assert!(cache.get("123456789", 9).is_none());
        cache.insert(entry("123456789", 3, 1024));
        assert_eq!(cache.len(), 2);
        assert!(cache.get("123456789", 1).is_none());
        assert!(cache.get("123456789", 2).is_some());
        assert!(cache.get("123456789", 3).is_some());
        cache.remove("123456789", 3);
        assert_eq!(cache.len(), 1);
        assert!(cache.get("123456789", 3).is_none());

        let mut bounded = EnhanceCache::default();
        bounded.insert(entry("123456789", 10, MAX_CACHE_BYTES / 2 + 1));
        bounded.insert(entry("123456789", 11, MAX_CACHE_BYTES / 2 + 1));
        assert_eq!(bounded.len(), 1);
        assert!(bounded.get("123456789", 10).is_none());
        assert!(bounded.get("123456789", 11).is_some());
        assert!(bounded.total_bytes <= MAX_CACHE_BYTES);
    }

    #[test]
    fn triage_and_enhance_caches_invalidate_on_build_target_and_data_revisions() {
        let runtime = nsh_core::element::Runtime::default();
        let _entered = runtime.enter();
        let revisions = RoleDataRevisions::new();
        let mut triage = TriageCache::default();
        let mut enhance = EnhanceCache::default();
        triage.insert(entry("123456789", 7, 4));
        enhance.insert(CachedEnhancement {
            uid: "123456789".into(),
            snapshot_id: 7,
            artifacts: Vec::new(),
            analysis: artifact_engine::EnhanceAnalysis {
                cancelled: false,
                targets: Vec::new(),
                candidates: Vec::new(),
                excluded_count: 0,
                total_candidates: 0,
            },
            estimated_bytes: 128,
        });
        assert!(
            triage
                .get("123456789", 7, TriageSettings::default())
                .is_some()
        );
        assert!(enhance.get("123456789", 7).is_some());

        revisions.notify(RoleDataChanges::planner_only());
        assert!(
            triage
                .get("123456789", 7, TriageSettings::default())
                .is_none()
        );
        assert!(enhance.get("123456789", 7).is_none());

        triage.insert(entry("123456789", 7, 4));
        enhance.insert(CachedEnhancement {
            uid: "123456789".into(),
            snapshot_id: 7,
            artifacts: Vec::new(),
            analysis: artifact_engine::EnhanceAnalysis {
                cancelled: false,
                targets: Vec::new(),
                candidates: Vec::new(),
                excluded_count: 0,
                total_candidates: 0,
            },
            estimated_bytes: 128,
        });
        assert!(
            triage
                .get("123456789", 7, TriageSettings::default())
                .is_some()
        );
        assert!(enhance.get("123456789", 7).is_some());

        revisions.sync_data(DataRevision::Pack(1));
        assert!(
            triage
                .get("123456789", 7, TriageSettings::default())
                .is_none()
        );
        assert!(enhance.get("123456789", 7).is_none());
    }

    #[test]
    fn cache_entry_estimate_stays_below_memory_redline() {
        let report = report(2_500);
        let filters = FilterPlan {
            sets: Vec::new(),
            target_count: 12,
            clause_count: 0,
        };
        let bytes = estimate_bytes(&[], &report, &filters);
        assert!(bytes > 0);
        assert!(bytes < 12 * 1024 * 1024);
    }
}
