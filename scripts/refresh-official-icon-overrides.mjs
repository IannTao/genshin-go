#!/usr/bin/env node
// Regenerates assets/official-icon-overrides.json from official sources.
//
// The official game-record CDN (upload-os-bbs.mihoyo.com/game_record/genshin)
// stopped receiving new Genshin assets around 3.7; entries added from 4.0 on
// return 404 there. This script HEAD-checks that CDN, reads the matching icons
// from the official HoYoWiki (wiki.hoyolab.com), and records a GOOD-key
// override only for missing assets. Override hosts are all inside the existing
// ImageCache trusted suffixes (hoyoverse.com / hoyolab.com); no whitelist is
// relaxed. Run manually when refreshing the encyclopedia pack:
//
//   node scripts/refresh-official-icon-overrides.mjs
//
// Optional --cache-dir <dir> keeps intermediate wiki/HEAD responses for reruns.

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const packPath = path.join(repoRoot, 'assets', 'encyclopedia-v3.json');
const outputPath = path.join(repoRoot, 'assets', 'official-icon-overrides.json');
const cacheDirArg = process.argv.indexOf('--cache-dir');
const cacheDir = cacheDirArg > 0 && process.argv[cacheDirArg + 1]
  ? path.resolve(process.argv[cacheDirArg + 1])
  : null;
const memoryCache = new Map();

const enc = JSON.parse(fs.readFileSync(packPath, 'utf8'));
const ORIGIN = 'https://upload-os-bbs.mihoyo.com/game_record/genshin';
const WIKI_API = 'https://sg-wiki-api.hoyolab.com/hoyowiki/genshin/wapi';
const wikiHeaders = {
  'x-rpc-language': 'zh-cn',
  'x-rpc-wiki_app': 'genshin',
  'User-Agent': 'Mozilla/5.0',
  Referer: 'https://wiki.hoyolab.com/',
  'Content-Type': 'application/json',
};

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function cachedJson(name, loader) {
  if (memoryCache.has(name)) return memoryCache.get(name);
  const file = cacheDir ? path.join(cacheDir, name) : null;
  if (file && fs.existsSync(file)) {
    const value = JSON.parse(fs.readFileSync(file, 'utf8'));
    memoryCache.set(name, value);
    return value;
  }
  const value = await loader();
  memoryCache.set(name, value);
  if (file) {
    fs.mkdirSync(cacheDir, { recursive: true });
    fs.writeFileSync(file, JSON.stringify(value));
  }
  return value;
}

async function requestJson(url, options = {}) {
  let lastError;
  for (let attempt = 0; attempt < 3; attempt++) {
    try {
      const response = await fetch(url, { ...options, signal: AbortSignal.timeout(30000) });
      if (!response.ok) throw new Error(`HTTP ${response.status} for ${url}`);
      return await response.json();
    } catch (error) {
      lastError = error;
      await sleep(400 * (attempt + 1));
    }
  }
  throw lastError;
}

async function fetchEntryList(menuId, page) {
  const url = `${WIKI_API}/get_entry_page_list?menu_id=${menuId}&page_num=${page}&page_size=30`;
  return await requestJson(url, { method: 'POST', headers: wikiHeaders, body: '{}' });
}

async function fetchMenuAll(menuId) {
  return await cachedJson(`wiki-menu-${menuId}.json`, async () => {
    const all = [];
    for (let page = 1; page <= 100; page++) {
      const response = await fetchEntryList(menuId, page);
      const list = response.data?.list || [];
      all.push(...list);
      if (list.length < 30) break;
    }
    return all;
  });
}

async function fetchMenu9All() {
  return await cachedJson('wiki-menu-9-full.json', async () => {
    const filtersResponse = await requestJson(`${WIKI_API}/get_menu_filters?menu_id=9`, { headers: wikiHeaders });
    const valueIds = [];
    for (const filter of filtersResponse.data?.filters || []) {
      if (String(filter.id) === '42') continue; // quality filter covers everything; other filters partition it
      for (const value of filter.values || []) valueIds.push(String(value.id));
    }
    const byId = new Map();
    let index = 0;
    async function worker() {
      while (index < valueIds.length) {
        const filterId = valueIds[index++];
        for (let page = 1; page <= 100; page++) {
          const response = await requestJson(`${WIKI_API}/get_entry_page_list`, {
            method: 'POST',
            headers: wikiHeaders,
            body: JSON.stringify({ filters: [filterId], menu_id: 9, page_num: page, page_size: 30 }),
          });
          const list = response.data?.list || [];
          for (const entry of list) byId.set(entry.entry_page_id, entry);
          if (list.length < 30) break;
        }
      }
    }
    await Promise.all(Array.from({ length: 6 }, worker));
    return [...byId.values()];
  });
}

const norm = (value) => value
  .trim()
  .replace(/\s+/g, ' ')
  .replace(/[「」『』“”"']/g, '')
  .replace(/\s+/g, '');
const cleanUrl = (raw) => {
  if (!raw) return null;
  try {
    return new URL(raw.trim()).toString();
  } catch {
    return null;
  }
};
function byName(list) {
  const exact = new Map();
  const normalized = new Map();
  for (const item of list) {
    const name = item.name.trim();
    if (!exact.has(name)) exact.set(name, []);
    exact.get(name).push(item);
    const key = norm(name);
    if (!normalized.has(key)) normalized.set(key, []);
    normalized.get(key).push(item);
  }
  return { exact, normalized };
}
function candidates(map, name) {
  if (map.exact.has(name.trim())) return map.exact.get(name.trim());
  return map.normalized.get(norm(name)) || [];
}

async function headStatus(url) {
  for (let attempt = 0; attempt < 2; attempt++) {
    try {
      const response = await fetch(url, { method: 'HEAD', signal: AbortSignal.timeout(15000) });
      return response.status;
    } catch {
      await sleep(200);
    }
  }
  return 'ERR';
}

async function headMany(items) {
  let index = 0;
  const missing = [];
  async function worker() {
    while (index < items.length) {
      const item = items[index++];
      if (await headStatus(item.url) !== 200) missing.push(item);
    }
  }
  await Promise.all(Array.from({ length: 24 }, worker));
  return missing;
}

const suffixToSlotSuffix = { flower: '4', plume: '2', sands: '5', goblet: '1', circlet: '3' };
const suffixToWikiSlot = {
  1: 'goblet_of_eonothem',
  2: 'plume_of_death',
  3: 'circlet_of_logos',
  4: 'flower_of_life',
  5: 'sands_of_eon',
};

const coreUrls = [];
for (const character of enc.characters) {
  coreUrls.push({
    cat: 'char',
    id: character.id,
    name: character.name,
    key: character.key,
    icon: character.iconName,
    url: `${ORIGIN}/character_icon/${character.iconName}.png`,
  });
}
for (const weapon of enc.weapons) {
  coreUrls.push({
    cat: 'weapon',
    id: weapon.id,
    name: weapon.name,
    key: weapon.key,
    icon: weapon.iconName,
    url: `${ORIGIN}/equip/${weapon.iconName}.png`,
  });
}
for (const set of enc.artifactSets) {
  for (const slot of set.slots) {
    const suffix = suffixToSlotSuffix[slot];
    if (!suffix) continue;
    const icon = `${set.iconName.replace(/_[1-5]$/, '')}_${suffix}`;
    coreUrls.push({
      cat: 'artifact',
      id: set.id,
      name: set.name,
      key: set.key,
      slot,
      icon,
      url: `${ORIGIN}/equip/${icon}.png`,
    });
  }
}
const materialUrls = enc.materials
  .filter((material) => material.iconName && material.iconName.trim())
  .map((material) => ({
    id: material.id,
    key: material.key,
    name: material.name,
    icon: material.iconName,
    url: `${ORIGIN}/equip/${material.iconName}.png`,
  }));

const missingCore = await cachedJson('cdn-missing-core.json', () => headMany(coreUrls));
const missingMaterials = await cachedJson('cdn-missing-materials.json', () => headMany(materialUrls));

const wikiChars = await fetchMenuAll(2);
const wikiWeapons = await fetchMenuAll(4);
const wikiSets = await fetchMenuAll(5);
const wikiMats = await fetchMenu9All();
const wikiAnimals = await fetchMenuAll(15);

const maps = { characters: {}, weapons: {}, artifactSets: {}, materials: {} };
const gaps = [];
function put(section, key, url, context) {
  const clean = cleanUrl(url);
  if (!clean || !clean.startsWith('https://')) {
    gaps.push({ context, key, reason: 'invalid wiki URL' });
    return false;
  }
  if (maps[section][key] && maps[section][key] !== clean) {
    gaps.push({ context, key, reason: 'conflicting wiki URL' });
    return false;
  }
  maps[section][key] = clean;
  return true;
}

const charMap = byName(wikiChars);
for (const entry of missingCore.filter((item) => item.cat === 'char')) {
  const found = candidates(charMap, entry.name);
  if (found.length === 0) gaps.push({ context: `character ${entry.name}`, key: entry.key });
  else put('characters', entry.key, found[0].icon_url, `character ${entry.name}`);
}
const weaponMap = byName(wikiWeapons);
for (const entry of missingCore.filter((item) => item.cat === 'weapon')) {
  const found = candidates(weaponMap, entry.name);
  if (found.length === 0) gaps.push({ context: `weapon ${entry.name}`, key: entry.key });
  else put('weapons', entry.key, found[0].icon_url, `weapon ${entry.name}`);
}

const missingArtifact = missingCore.filter((item) => item.cat === 'artifact');
const missingArtifactIcons = new Set(missingArtifact.map((item) => item.icon));
const setIconMap = new Map(wikiSets.map((item) => [item.name.trim(), item]));
for (const set of enc.artifactSets) {
  if (!missingArtifactIcons.has(set.iconName)) continue;
  const wiki = setIconMap.get(set.name.trim());
  if (!wiki) gaps.push({ context: `artifact ${set.name} set`, key: `${set.key}:set` });
  else put('artifactSets', `${set.key}:set`, wiki.icon_url, `artifact ${set.name} set`);
}
const artifactPages = await cachedJson('wiki-artifact-pages.json', async () => {
  const pages = {};
  for (const set of enc.artifactSets) {
    if (!missingArtifactIcons.has(set.iconName)) continue;
    const wiki = setIconMap.get(set.name.trim());
    if (!wiki) continue;
    const response = await requestJson(`${WIKI_API}/entry_page?entry_page_id=${wiki.entry_page_id}`, { headers: wikiHeaders });
    const component = (response.data?.page?.modules || [])
      .flatMap((module) => module.components || [])
      .find((entry) => entry.component_id === 'artifact_list');
    const slots = {};
    try {
      const data = JSON.parse(component.data);
      for (const [slot, value] of Object.entries(data || {})) {
        if (value && value.icon_url) slots[slot] = value.icon_url;
      }
    } catch {
      // Keep an empty slot map so the gap audit records missing icons.
    }
    pages[set.name.trim()] = slots;
  }
  return pages;
});
const seenArtifactSlots = new Set();
for (const entry of missingArtifact) {
  const slotKey = `${entry.key}:${entry.slot}`;
  if (seenArtifactSlots.has(slotKey)) continue;
  seenArtifactSlots.add(slotKey);
  const suffix = entry.icon.slice(entry.icon.lastIndexOf('_') + 1);
  const url = artifactPages[entry.name]?.[suffixToWikiSlot[suffix]];
  if (!url) gaps.push({ context: `artifact ${entry.name} ${entry.slot}`, key: slotKey });
  else put('artifactSets', slotKey, url, `artifact ${entry.name} ${entry.slot}`);
}

const packMatById = new Map(enc.materials.map((material) => [material.id, material]));
const matMap = byName(wikiMats.concat(wikiAnimals));
function scoreCandidate(item) {
  const url = item.icon_url || '';
  let score = 0;
  if (/bbs\.hoyolab\.com\/hoyowiki\/picture\/object\/.+_icon\.png$/i.test(url)) score += 8;
  if (/\.png(\?|$)/i.test(url)) score += 4;
  else if (/\.jpe?g(\?|$)/i.test(url)) score -= 2;
  const raw = JSON.stringify(item.filter_values || {});
  if (raw.includes('任务道具') || raw.includes('"4255"')) score -= 5;
  if (raw.includes('活动物品') || raw.includes('"4261"')) score -= 3;
  if (['食材', '素材', '养成', '武器', '圣遗物', '鱼'].some((word) => raw.includes(word))) score += 2;
  if (raw.includes('生物志')) score += 1;
  return score;
}
function scoreForMaterial(item, material) {
  let score = scoreCandidate(item);
  const raw = JSON.stringify(item.filter_values || {});
  if (material?.rarity && raw.includes('"' + '★'.repeat(material.rarity) + '"')) score += 1;
  return score;
}
const normalCategories = new Set([
  '食物', '食材', '角色与武器培养素材', '角色培养素材', '角色突破素材',
  '角色天赋素材', '武器突破素材', '圣遗物强化素材', '武器强化素材',
  '枫丹区域特产', '须弥区域特产', '纳塔区域特产', '挪德卡莱区域特产',
  '至冬区域特产', '蒙德区域特产', '璃月区域特产', '稻妻区域特产', '鱼',
]);
async function searchWiki(name) {
  const url = `${WIKI_API}/search?keyword=${encodeURIComponent(name.trim())}&lang=zh-cn&size=5`;
  try {
    const response = await requestJson(url, { headers: wikiHeaders });
    const exact = (response.data?.list || []).filter((item) => norm(item.name) === norm(name));
    const menus = ['物产志', '生物志', '装备图鉴', '人物志'];
    const useful = exact.filter((item) => menus.includes(item.menu?.name));
    return useful.length > 0 ? useful : exact;
  } catch {
    return [];
  }
}
const missingMats = [...new Map(missingMaterials.map((item) => [item.id, item])).values()];
for (const entry of missingMats) {
  const material = packMatById.get(entry.id);
  if (!material) {
    gaps.push({ context: `material ${entry.id} ${entry.name}`, key: String(entry.id) });
    continue;
  }
  const found = candidates(matMap, entry.name);
  if (found.length > 0) {
    const sorted = found.slice().sort((left, right) => scoreForMaterial(right, material) - scoreForMaterial(left, material));
    put('materials', material.key, sorted[0].icon_url, `material ${entry.id} ${entry.name}`);
    continue;
  }
  if (normalCategories.has(material.categoryText)
    && !entry.name.includes('test')
    && !entry.name.includes('测试')) {
    const searched = await searchWiki(entry.name);
    if (searched.length > 0) {
      const sorted = searched.slice().sort((left, right) => scoreCandidate(right) - scoreCandidate(left));
      if (put('materials', material.key, sorted[0].icon_url, `material ${entry.id} ${entry.name} (search)`)) {
        continue;
      }
    }
  }
  gaps.push({ context: `material ${entry.id} ${entry.name}`, key: material.key });
}

const sortMap = (map) => Object.fromEntries(Object.keys(map).sort().map((key) => [key, map[key]]));
const document = {
  format: 'genshin-go-official-icon-overrides',
  version: 2,
  source: 'Official HoYoWiki (wiki.hoyolab.com / sg-wiki-api.hoyolab.com) icons, used only when the official game-record CDN lacks that asset. All URLs stay within the existing ImageCache trusted hosts.',
  characters: sortMap(maps.characters),
  weapons: sortMap(maps.weapons),
  artifactSets: sortMap(maps.artifactSets),
  materials: sortMap(maps.materials),
};
fs.writeFileSync(outputPath, JSON.stringify(document, null, 2) + '\n');
console.log('wrote', outputPath, Object.fromEntries(Object.entries(maps).map(([key, value]) => [key, Object.keys(value).length])));
console.log('gaps', gaps.length);
