/**
 * Decides whether an achievement icon request can resolve to a cached official
 * asset. Group id 0 is the global "天地万象" catalogue entry; reward items
 * still require a positive id.
 */
export function shouldResolveAchievementIcon(kind: "group" | "item", id: number): boolean {
  if (!Number.isFinite(id) || id < 0) return false;
  return kind === "group" || id > 0;
}
