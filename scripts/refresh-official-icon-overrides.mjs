#!/usr/bin/env node
// Regenerates assets/official-icon-overrides.json from official sources.
//
// The official game-record CDN (upload-os-bbs.mihoyo.com/game_record/genshin)
// stopped receiving new Genshin assets around 3.7; entries added from 4.0 on
// return 404 there. This script HEAD-checks that CDN, reads the matching icons
// from the official HoYoWiki (wiki.hoyolab.com), and records a GOOD-key
// override only for missing assets. Override hosts are all inside the existing
// ImageCache trusted suffixes (hoyoverse.com / hoyolab.com); no whitelist is
// relaxed.
//
// Gacha entries are official character splash illustrations taken from each
// HoYoWiki character page's `header_img_url` (never the avatar/icon URL). Every
// gacha URL is validated on each run: non-empty HTTPS on a trusted host, HTTP
// 200 GET with image/* content type, a real PNG/JPEG/WebP magic header, and not
// equal to that character's avatar or wiki icon URL. Characters without a
// valid splash (including Traveler, which has no single page) are recorded as
// gaps and omitted; no avatar or hand-written URL is ever substituted.
//
// For all other sections refreshes are safe by default: an existing verified
// override is never cleared just because the wiki lookup or URL probe failed
// this run. New or changed wiki URLs are probed for HTTP 200 image/* before
// they replace anything, and unresolved entries are counted and logged. The
// file is written atomically only after the whole refresh succeeds.
//
//   node scripts/refresh-official-icon-overrides.mjs
//
// Options:
//   --cache-dir <dir>  keep intermediate wiki/HEAD responses for reruns.
//   --report <path>    write the full gap summary as JSON for diagnostics.

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const packPath = path.join(repoRoot, 'assets', 'encyclopedia-v3.json');
const outputPath = path.join(repoRoot, 'assets', 'official-icon-overrides.json');
function argumentValue(flag) {
  const index = process.argv.indexOf(flag);
  return index > 0 && process.argv[index + 1] ? path.resolve(process.argv[index + 1]) : null;
}
const cacheDir = argumentValue('--cache-dir');
const reportPath = argumentValue('--report');
const memoryCache = new Map();

const enc = JSON.parse(fs.readFileSync(packPath, 'utf8'));
const ORIGIN = 'https://upload-os-bbs.mihoyo.com/game_record/genshin';
const WIKI_API = 'https://sg-wiki-api.hoyolab.com/hoyowiki/genshin/wapi';
const TRUSTED_HOST_SUFFIXES = ['mihoyo.com', 'miyoushe.com', 'hoyoverse.com', 'hoyolab.com', 'yuanshen.com'];
const IMAGE_EXTENSIONS = new Set(['png', 'jpg', 'jpeg', 'gif', 'webp']);
const SECTIONS = [
  'characters',
  'weapons',
  'artifactSets',
  'materials',
  'achievementGroups',
  'enemies',
  'gacha',
  'skills',
  'passives',
  'constellations',
];
const wikiHeaders = {
  'x-rpc-language': 'zh-cn',
  'x-rpc-wiki_app': 'genshin',
  'User-Agent': 'Mozilla/5.0',
  Referer: 'https://wiki.hoyolab.com/',
  'Content-Type': 'application/json',
};

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function loadExistingOverrides() {
  if (!fs.existsSync(outputPath)) return Object.fromEntries(SECTIONS.map((section) => [section, {}]));
  let raw;
  try {
    raw = JSON.parse(fs.readFileSync(outputPath, 'utf8'));
  } catch (error) {
    throw new Error(`无法解析现有覆盖表 ${outputPath}：${error.message}；已中止刷新并保留原文件`);
  }
  if (!raw || typeof raw !== 'object' || raw.format !== 'genshin-go-official-icon-overrides') {
    throw new Error(`现有覆盖表 ${outputPath} 的 format 不匹配；已中止刷新并保留原文件`);
  }
  const maps = {};
  for (const section of SECTIONS) {
    const value = raw[section];
    if (value === undefined) {
      maps[section] = {};
    } else if (value && typeof value === 'object' && !Array.isArray(value)) {
      maps[section] = { ...value };
    } else {
      throw new Error(`现有覆盖表 ${outputPath} 的 ${section} 不是对象；已中止刷新并保留原文件`);
    }
  }
  return maps;
}

const existing = loadExistingOverrides();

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

function parseCharacterIconPage(page) {
  const talents = [];
  const constellations = [];
  for (const module of page?.modules || []) {
    for (const component of module.components || []) {
      if (component.component_id !== 'talent' && component.component_id !== 'summaryList') continue;
      let data;
      try {
        data = JSON.parse(component.data);
      } catch {
        continue;
      }
      if (component.component_id === 'talent') {
        for (const item of data.list || []) {
          if (item?.icon_url) talents.push({ title: item.title || '', icon_url: item.icon_url });
        }
      } else {
        for (const item of data.list || []) {
          if (item?.icon_url) constellations.push({ name: item.name || '', icon_url: item.icon_url });
        }
      }
    }
  }
  return {
    icon_url: page?.icon_url || null,
    header_img_url: page?.header_img_url || null,
    talents,
    constellations,
  };
}

const nonEmpty = (value) => typeof value === 'string' && value.trim().length > 0;
const norm = (value) => value
  .trim()
  .replace(/\s+/g, ' ')
  .replace(/[「」『』“”"']/g, '')
  .replace(/[・·•‧]/g, '')
  .replace(/\s+/g, '')
  .replace(/[。.!！?？…]+$/g, '');
const compactName = (value) => norm(value).replace(/[()（）]/g, '');
const ELEMENT_ZH = {
  Anemo: '风',
  Geo: '岩',
  Electro: '雷',
  Hydro: '水',
  Pyro: '火',
  Cryo: '冰',
  Dendro: '草',
};

function characterDepots(character) {
  if (character.skillDepots?.kind === 'traveler') {
    return character.skillDepots.depot.skillDepots.map((depot) => ({
      element: depot.element,
      skills: depot.skills,
    }));
  }
  return [{ element: null, skills: character.skillDepots.depot }];
}
const cleanUrl = (raw) => {
  if (!raw) return null;
  try {
    return new URL(raw.trim()).toString();
  } catch {
    return null;
  }
};
function isTrustedHost(host) {
  const lowered = host.toLowerCase();
  return TRUSTED_HOST_SUFFIXES.some((suffix) => lowered === suffix || lowered.endsWith(`.${suffix}`));
}
function isAllowedIconUrl(raw) {
  const clean = cleanUrl(raw);
  if (!clean) return false;
  const parsed = new URL(clean);
  if (parsed.protocol !== 'https:' || !parsed.hostname || !isTrustedHost(parsed.hostname)) return false;
  const extension = path.posix.extname(parsed.pathname).slice(1).toLowerCase();
  return IMAGE_EXTENSIONS.has(extension);
}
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

async function probeImage(url) {
  for (let attempt = 0; attempt < 2; attempt++) {
    try {
      const response = await fetch(url, {
        method: 'HEAD',
        headers: { 'User-Agent': 'Mozilla/5.0', Referer: 'https://wiki.hoyolab.com/' },
        signal: AbortSignal.timeout(15000),
      });
      const contentType = (response.headers.get('content-type') || '').toLowerCase();
      if (response.status === 200 && contentType.startsWith('image/')) {
        return { ok: true, status: response.status, contentType };
      }
      return { ok: false, status: response.status, contentType };
    } catch (error) {
      if (attempt === 0) {
        await sleep(200);
        continue;
      }
      return { ok: false, status: 'ERR', contentType: error.message };
    }
  }
  return { ok: false, status: 'ERR', contentType: '' };
}

async function probeMany(urls) {
  const unique = [...new Set(urls)];
  const results = new Map();
  let index = 0;
  async function worker() {
    while (index < unique.length) {
      const url = unique[index++];
      results.set(url, await probeImage(url));
    }
  }
  await Promise.all(Array.from({ length: 12 }, worker));
  return results;
}

function imageMagic(bytes) {
  if (
    bytes.length >= 8 &&
    bytes[0] === 0x89 &&
    bytes[1] === 0x50 &&
    bytes[2] === 0x4e &&
    bytes[3] === 0x47 &&
    bytes[4] === 0x0d &&
    bytes[5] === 0x0a &&
    bytes[6] === 0x1a &&
    bytes[7] === 0x0a
  ) {
    return 'png';
  }
  if (bytes.length >= 3 && bytes[0] === 0xff && bytes[1] === 0xd8 && bytes[2] === 0xff) {
    return 'jpeg';
  }
  if (
    bytes.length >= 12 &&
    bytes[0] === 0x52 &&
    bytes[1] === 0x49 &&
    bytes[2] === 0x46 &&
    bytes[3] === 0x46 &&
    bytes[8] === 0x57 &&
    bytes[9] === 0x45 &&
    bytes[10] === 0x42 &&
    bytes[11] === 0x50
  ) {
    return 'webp';
  }
  return null;
}

async function probeGachaSplash(url) {
  for (let attempt = 0; attempt < 2; attempt++) {
    try {
      const response = await fetch(url, {
        method: 'GET',
        headers: { 'User-Agent': 'Mozilla/5.0', Referer: 'https://wiki.hoyolab.com/' },
        signal: AbortSignal.timeout(30000),
      });
      const contentType = (response.headers.get('content-type') || '').toLowerCase();
      if (response.status !== 200) {
        await response.body?.cancel().catch(() => {});
        return { ok: false, status: response.status, contentType, reason: 'HTTP status is not 200' };
      }
      if (!contentType.startsWith('image/')) {
        await response.body?.cancel().catch(() => {});
        return { ok: false, status: response.status, contentType, reason: 'content-type is not image/*' };
      }
      const bytes = new Uint8Array(await response.arrayBuffer());
      const format = imageMagic(bytes);
      if (!format) {
        return { ok: false, status: response.status, contentType, reason: 'response bytes lack PNG/JPEG/WebP magic' };
      }
      return { ok: true, status: response.status, contentType, format, bytes: bytes.length };
    } catch (error) {
      if (attempt === 0) {
        await sleep(250);
        continue;
      }
      return { ok: false, status: 'ERR', contentType: '', reason: `request failed: ${error.message}` };
    }
  }
  return { ok: false, status: 'ERR', contentType: '', reason: 'request failed' };
}

const gachaValidationCachePath = cacheDir ? path.join(cacheDir, 'gacha-validation-cache.json') : null;
let gachaValidationCache = {};
if (gachaValidationCachePath && fs.existsSync(gachaValidationCachePath)) {
  try {
    const parsed = JSON.parse(fs.readFileSync(gachaValidationCachePath, 'utf8'));
    if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) gachaValidationCache = parsed;
  } catch {
    // Corrupt cache entries are simply ignored and re-probed.
  }
}

async function validateGachaSplashes(urls) {
  const unique = [...new Set(urls)];
  const results = new Map();
  let index = 0;
  let dirty = false;
  async function worker() {
    while (index < unique.length) {
      const url = unique[index++];
      const cached = gachaValidationCache[url];
      if (cached && cached.ok) {
        results.set(url, cached);
        continue;
      }
      const result = await probeGachaSplash(url);
      results.set(url, result);
      if (result.ok) {
        gachaValidationCache[url] = result;
        dirty = true;
      }
    }
  }
  await Promise.all(Array.from({ length: 6 }, worker));
  if (dirty && gachaValidationCachePath) {
    fs.mkdirSync(cacheDir, { recursive: true });
    fs.writeFileSync(gachaValidationCachePath, JSON.stringify(gachaValidationCache));
  }
  return results;
}

const suffixToSlotSuffix = { flower: '4', plume: '2', sands: '5', goblet: '1', circlet: '3' };
const suffixToWikiSlot = {
  1: 'goblet_of_eonothem',
  2: 'plume_of_death',
  3: 'circlet_of_logos',
  4: 'flower_of_life',
  5: 'sands_of_eon',
};

const packCharacters = new Map(enc.characters.map((character) => [character.key, character]));
function findWikiCharacter(list, rawName, byNameMap) {
  if (!rawName) return null;
  if (byNameMap) {
    const exact = candidates(byNameMap, rawName);
    if (exact.length > 0) return exact[0];
  }
  const target = compactName(rawName);
  return list.find((item) => compactName(item.name) === target) || null;
}
function wikiEntryName(character, element) {
  return character.key === 'Traveler' ? `旅行者${ELEMENT_ZH[element] || element}` : character.name;
}
function wikiNameMap(wikiChars) {
  return byName(wikiChars);
}
const packWeapons = new Map(enc.weapons.map((weapon) => [weapon.key, weapon]));
const packArtifactSets = new Map(enc.artifactSets.map((set) => [set.key, set]));
const packMaterials = new Map(enc.materials.map((material) => [material.key, material]));
const packMaterialById = new Map(enc.materials.map((material) => [material.id, material]));
const packGroups = new Map(enc.achievementGroups.map((group) => [String(group.id), group]));
const packEnemies = new Map(enc.enemies.map((enemy) => [String(enemy.id), enemy]));
const validArtifactSlots = new Set(['flower', 'plume', 'sands', 'goblet', 'circlet', 'set']);
const slotIconUrlField = {
  flower: 'flowerIconUrl',
  plume: 'plumeIconUrl',
  sands: 'sandsIconUrl',
  goblet: 'gobletIconUrl',
  circlet: 'circletIconUrl',
};

function parseAbilityKey(key) {
  const parts = key.split(':');
  if (parts.length === 2) return { characterKey: parts[0], element: null, suffix: parts[1] };
  if (parts.length === 3 && parts[0] === 'Traveler') {
    return { characterKey: parts[0], element: parts[1], suffix: parts[2] };
  }
  return null;
}
function abilityDepot(character, element) {
  const depots = characterDepots(character);
  if (character.key === 'Traveler') {
    if (!element) return null;
    return depots.find((depot) => depot.element === element)?.skills || null;
  }
  return depots[0]?.skills || null;
}
const skillSlots = new Set(['normalAttack', 'elementalSkill', 'elementalBurst']);
function overrideKeyStillRelevant(section, key) {
  if (section === 'gacha') {
    const character = packCharacters.get(key);
    return Boolean(character) && character.key !== 'Traveler' && nonEmpty(character.iconName);
  }
  if (section === 'skills' || section === 'passives' || section === 'constellations') {
    const parsed = parseAbilityKey(key);
    if (!parsed) return false;
    const character = packCharacters.get(parsed.characterKey);
    if (!character) return false;
    const depot = abilityDepot(character, parsed.element);
    if (!depot) return false;
    if (section === 'skills') {
      return skillSlots.has(parsed.suffix) && nonEmpty(depot[parsed.suffix]?.iconName);
    }
    if (section === 'passives') {
      if (!/^\d+$/.test(parsed.suffix)) return false;
      const passive = depot.passives?.[Number(parsed.suffix)];
      return Boolean(passive) && nonEmpty(passive.iconName);
    }
    if (!/^[1-6]$/.test(parsed.suffix)) return false;
    const constellation = (depot.constellations || []).find(
      (row) => String(row.level) === parsed.suffix,
    );
    return Boolean(constellation) && nonEmpty(constellation.iconName);
  }

  if (section === 'characters') {
    const character = packCharacters.get(key);
    return Boolean(character) && !nonEmpty(character.iconUrl) && nonEmpty(character.iconName);
  }
  if (section === 'weapons') {
    const weapon = packWeapons.get(key);
    return Boolean(weapon) && !nonEmpty(weapon.iconUrl) && nonEmpty(weapon.iconName);
  }
  if (section === 'materials') {
    const material = packMaterials.get(key);
    return Boolean(material) && !nonEmpty(material.iconUrl) && nonEmpty(material.iconName);
  }
  if (section === 'achievementGroups') {
    const group = packGroups.get(key);
    return Boolean(group) && !nonEmpty(group.iconUrl) && nonEmpty(group.iconName);
  }
  if (section === 'enemies') {
    const enemy = packEnemies.get(key);
    return Boolean(enemy) && !nonEmpty(enemy.iconUrl) && nonEmpty(enemy.iconName);
  }
  const separator = key.lastIndexOf(':');
  if (separator <= 0) return false;
  const setKey = key.slice(0, separator);
  const slot = key.slice(separator + 1);
  const set = packArtifactSets.get(setKey);
  if (!set || !validArtifactSlots.has(slot) || nonEmpty(set.iconUrl)) return false;
  if (slot === 'set') return nonEmpty(set.iconName);
  if (!set.slots.includes(slot)) return false;
  return !nonEmpty(set[slotIconUrlField[slot]]);
}

const coreUrls = [];
for (const character of enc.characters) {
  if (nonEmpty(character.iconUrl)) continue;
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
  if (nonEmpty(weapon.iconUrl)) continue;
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
  if (nonEmpty(set.iconUrl)) continue;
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
  .filter((material) => !nonEmpty(material.iconUrl) && nonEmpty(material.iconName))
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

const resolved = Object.fromEntries(SECTIONS.map((section) => [section, {}]));
const gaps = [];
function put(section, key, url, context) {
  const clean = cleanUrl(url);
  if (!clean || !isAllowedIconUrl(clean)) {
    gaps.push({ context, key, reason: 'invalid or non-whitelisted wiki URL', url: url || null });
    return false;
  }
  if (resolved[section][key] && resolved[section][key] !== clean) {
    gaps.push({ context, key, reason: 'conflicting wiki URL' });
    return false;
  }
  resolved[section][key] = clean;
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
  '消耗品', '小道具', '精炼材料',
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
const searchQueue = [];
for (const entry of missingMats) {
  const material = packMaterialById.get(entry.id);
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
    searchQueue.push({ entry, material });
    continue;
  }
  gaps.push({ context: `material ${entry.id} ${entry.name}`, key: material.key });
}
let searchIndex = 0;
async function searchWorker() {
  while (searchIndex < searchQueue.length) {
    const { entry, material } = searchQueue[searchIndex++];
    const searched = await searchWiki(entry.name);
    if (searched.length > 0) {
      const sorted = searched.slice().sort((left, right) => scoreCandidate(right) - scoreCandidate(left));
      if (put('materials', material.key, sorted[0].icon_url, `material ${entry.id} ${entry.name} (search)`)) {
        continue;
      }
    }
    gaps.push({ context: `material ${entry.id} ${entry.name}`, key: material.key });
  }
}
await Promise.all(Array.from({ length: 6 }, searchWorker));

for (const group of enc.achievementGroups) {
  if (nonEmpty(group.iconUrl) || !nonEmpty(group.iconName)) continue;
  const key = String(group.id);
  try {
    const response = await requestJson(
      `${WIKI_API}/search?keyword=${encodeURIComponent(group.name.trim())}&lang=zh-cn&size=10`,
      { headers: wikiHeaders },
    );
    const exact = (response.data?.list || []).filter((item) => norm(item.name) === norm(group.name));
    const match =
      exact.find((item) => item.menu && item.menu.id === '52') ||
      exact.find((item) => item.menu && item.menu.name === '达成成就') ||
      exact[0];
    if (!match || !match.icon_url) {
      gaps.push({ context: `achievementGroup ${group.name}`, key });
    } else {
      put('achievementGroups', key, match.icon_url, `achievementGroup ${group.name}`);
    }
  } catch (error) {
    gaps.push({ context: `achievementGroup ${group.name}`, key, reason: `wiki search failed: ${error.message}` });
  }
}

const wikiNameLookup = byName(wikiChars);
const characterWikiPages = new Map();
for (const character of enc.characters) {
  for (const depot of characterDepots(character)) {
    const wiki = findWikiCharacter(
      wikiChars,
      wikiEntryName(character, depot.element),
      wikiNameLookup,
    );
    if (wiki) characterWikiPages.set(String(wiki.entry_page_id), wiki.name);
  }
}
const wikiCharacterIcons = await cachedJson('wiki-character-icons.json', async () => {
  const pages = {};
  const entries = [...characterWikiPages.entries()];
  let index = 0;
  async function worker() {
    while (index < entries.length) {
      const [pageId] = entries[index++];
      const response = await requestJson(
        `${WIKI_API}/entry_page?entry_page_id=${pageId}`,
        { headers: wikiHeaders },
      );
      pages[pageId] = parseCharacterIconPage(response.data?.page);
    }
  }
  await Promise.all(Array.from({ length: 6 }, worker));
  return pages;
});
function wikiPageFor(character, element) {
  const wiki = findWikiCharacter(
    wikiChars,
    wikiEntryName(character, element),
    wikiNameLookup,
  );
  return wiki ? wikiCharacterIcons[String(wiki.entry_page_id)] : null;
}

function characterAvatarUrls(character) {
  const urls = new Set();
  const add = (value) => {
    const clean = cleanUrl(value);
    if (clean && isAllowedIconUrl(clean)) urls.add(clean);
  };
  add(character.iconUrl);
  if (nonEmpty(character.iconName)) add(`${ORIGIN}/character_icon/${character.iconName}.png`);
  add(resolved.characters[character.key]);
  add(existing.characters[character.key]);
  const page = wikiPageFor(character, null);
  if (page?.icon_url) add(page.icon_url);
  return urls;
}

const characterAvatars = new Map();
for (const character of enc.characters) {
  characterAvatars.set(character.key, characterAvatarUrls(character));
  if (character.key === 'Traveler') {
    gaps.push({
      context: 'gacha Traveler',
      key: character.key,
      reason: 'Traveler has no single HoYoWiki splash entry; gacha stays unavailable',
    });
    continue;
  }
  const page = wikiPageFor(character, null);
  if (!page) {
    gaps.push({
      context: `gacha ${character.name}`,
      key: character.key,
      reason: 'missing HoYoWiki character page for gacha splash',
    });
    continue;
  }
  const splash = nonEmpty(page.header_img_url) ? cleanUrl(page.header_img_url) : null;
  if (!splash) {
    gaps.push({
      context: `gacha ${character.name}`,
      key: character.key,
      reason: 'HoYoWiki character page has no header_img_url',
    });
    continue;
  }
  if (characterAvatars.get(character.key).has(splash)) {
    gaps.push({
      context: `gacha ${character.name}`,
      key: character.key,
      url: splash,
      reason: 'HoYoWiki header_img_url equals the character avatar URL',
    });
    continue;
  }
  put('gacha', character.key, splash, `gacha ${character.name}`);
}

function matchTalentEntry(list, name) {
  const target = norm(name);
  if (!target) return null;
  const exact = list.find((item) => norm(item.title) === target);
  if (exact) return exact;
  return list.find((item) => norm(item.title).endsWith(target)) || null;
}
function matchConstellationEntry(list, name) {
  const target = norm(name);
  return list.find((item) => norm(item.name) === target) || null;
}
for (const character of enc.characters) {
  for (const depot of characterDepots(character)) {
    const page = wikiPageFor(character, depot.element);
    const prefix = depot.element
      ? `${character.key}:${depot.element}`
      : character.key;
    if (!page) {
      gaps.push({ context: `character ${character.name}`, key: prefix, reason: 'missing HoYoWiki character page' });
      continue;
    }
    for (const slot of ['normalAttack', 'elementalSkill', 'elementalBurst']) {
      const skill = depot.skills[slot];
      if (!skill || !nonEmpty(skill.iconName)) continue;
      const key = `${prefix}:${slot}`;
      const found = matchTalentEntry(page.talents, skill.name);
      if (!found) {
        gaps.push({ context: `skill ${character.name} ${skill.name}`, key });
        continue;
      }
      put('skills', key, found.icon_url, `skill ${character.name} ${skill.name}`);
    }
    for (const [index, passive] of (depot.skills.passives || []).entries()) {
      if (!nonEmpty(passive.iconName)) continue;
      const key = `${prefix}:${index}`;
      const found = matchTalentEntry(page.talents, passive.name);
      if (!found) {
        gaps.push({ context: `passive ${character.name} ${passive.name}`, key });
        continue;
      }
      put('passives', key, found.icon_url, `passive ${character.name} ${passive.name}`);
    }
    for (const constellation of depot.skills.constellations || []) {
      if (!nonEmpty(constellation.iconName)) continue;
      const key = `${prefix}:${constellation.level}`;
      const found = matchConstellationEntry(page.constellations, constellation.name);
      if (!found) {
        gaps.push({ context: `constellation ${character.name} ${constellation.name}`, key });
        continue;
      }
      put('constellations', key, found.icon_url, `constellation ${character.name} ${constellation.name}`);
    }
  }
}

const merged = Object.fromEntries(SECTIONS.map((section) => [section, {}]));
const removedBeforeProbe = [];
for (const section of SECTIONS) {
  // Gacha rows are never carried over: each must be re-derived from the wiki
  // character page header_img_url and pass full splash validation this run.
  if (section === 'gacha') continue;
  for (const [key, url] of Object.entries(existing[section])) {
    if (!overrideKeyStillRelevant(section, key)) {
      removedBeforeProbe.push({ section, key, reason: 'key no longer matches a pack entry missing an icon URL' });
      continue;
    }
    if (!isAllowedIconUrl(url)) {
      removedBeforeProbe.push({ section, key, reason: 'existing URL is not a whitelisted HTTPS image' });
      gaps.push({ context: `${section}/${key}`, key, reason: 'dropped existing non-whitelisted URL', url });
      continue;
    }
    merged[section][key] = url;
  }
}

const pending = [];
for (const section of SECTIONS) {
  if (section === 'gacha') continue;
  for (const [key, url] of Object.entries(resolved[section])) {
    if (!overrideKeyStillRelevant(section, key)) {
      gaps.push({ context: `${section}/${key}`, key, reason: 'resolved URL does not map to a pack entry missing an icon URL' });
      continue;
    }
    const oldUrl = merged[section][key];
    if (oldUrl === url) continue;
    pending.push({ section, key, url, oldUrl });
  }
}
const probes = await probeMany(pending.map((item) => item.url));
const probeFailures = [];
for (const item of pending) {
  const probe = probes.get(item.url);
  if (probe.ok) {
    merged[item.section][item.key] = item.url;
    continue;
  }
  const reason = `new URL probe failed (${probe.status} ${probe.contentType || 'unknown content-type'})`;
  probeFailures.push({ context: `${item.section}/${item.key}`, key: item.key, url: item.url, oldRetained: Boolean(item.oldUrl), reason });
  gaps.push({
    context: `${item.section}/${item.key}`,
    key: item.key,
    url: item.url,
    reason: item.oldUrl ? `${reason}; retained existing verified URL` : `${reason}; skipped`,
  });
}

// Every gacha entry in the final document must be a distinct official splash
// image: not an avatar URL and backed by HTTP 200 image/* bytes with a valid
// PNG/JPEG/WebP magic header.
const gachaCandidates = [];
for (const [key, url] of Object.entries(resolved.gacha)) {
  const character = packCharacters.get(key);
  if (!character) continue;
  if (!overrideKeyStillRelevant('gacha', key)) {
    gaps.push({ context: `gacha ${character.name}`, key, reason: 'gacha URL does not map to a non-Traveler character with iconName' });
    continue;
  }
  const avatars = characterAvatars.get(key) || new Set();
  if (avatars.has(url)) {
    gaps.push({ context: `gacha ${character.name}`, key, url, reason: 'gacha URL equals the character avatar URL' });
    continue;
  }
  gachaCandidates.push({ key, url, name: character.name });
}
const gachaProbes = await validateGachaSplashes(gachaCandidates.map((item) => item.url));
for (const item of gachaCandidates) {
  const probe = gachaProbes.get(item.url);
  if (probe?.ok) {
    merged.gacha[item.key] = item.url;
    continue;
  }
  gaps.push({
    context: `gacha ${item.name}`,
    key: item.key,
    url: item.url,
    reason: `gacha splash validation failed (${probe?.status ?? 'ERR'} ${probe?.contentType || 'unknown content-type'}: ${probe?.reason || 'unknown error'})`,
  });
}

const sortMap = (map) => Object.fromEntries(Object.keys(map).sort().map((key) => [key, map[key]]));
const document = {
  format: 'genshin-go-official-icon-overrides',
  version: 2,
  source: 'Official HoYoWiki (wiki.hoyolab.com / sg-wiki-api.hoyolab.com) icons, used only when the official game-record CDN lacks that asset. Talent and constellation icons come from character wiki pages; gacha entries are official character splash illustrations from each HoYoWiki character page header_img_url, verified as distinct from avatar icons and as real HTTP 200 PNG/JPEG/WebP images (characters without a verified splash are omitted, never replaced by an avatar). All URLs stay within the existing ImageCache trusted hosts.',
  characters: sortMap(merged.characters),
  weapons: sortMap(merged.weapons),
  artifactSets: sortMap(merged.artifactSets),
  materials: sortMap(merged.materials),
  achievementGroups: sortMap(merged.achievementGroups),
  enemies: sortMap(merged.enemies),
  gacha: sortMap(merged.gacha),
  skills: sortMap(merged.skills),
  passives: sortMap(merged.passives),
  constellations: sortMap(merged.constellations),
};

const changes = { added: 0, updated: 0, retained: 0, removed: 0 };
const changeDetails = { added: [], updated: [], removed: [...removedBeforeProbe] };
for (const section of SECTIONS) {
  for (const [key, url] of Object.entries(document[section])) {
    const oldUrl = existing[section][key];
    if (!oldUrl) {
      changes.added++;
      changeDetails.added.push(`${section}/${key}`);
    } else if (oldUrl !== url) {
      changes.updated++;
      changeDetails.updated.push(`${section}/${key}`);
    } else {
      changes.retained++;
    }
  }
  for (const key of Object.keys(existing[section])) {
    if (!(key in document[section])) changes.removed++;
  }
}

const counts = Object.fromEntries(SECTIONS.map((section) => [section, Object.keys(document[section]).length]));
const gapCounts = {
  characters: 0,
  weapons: 0,
  artifactSets: 0,
  materials: 0,
  achievementGroups: 0,
  gacha: 0,
  skills: 0,
  passives: 0,
  constellations: 0,
  other: 0,
};
for (const gap of gaps) {
  const context = String(gap.context || '');
  if (context.startsWith('character ') || context.startsWith('characters/')) gapCounts.characters++;
  else if (context.startsWith('weapon ') || context.startsWith('weapons/')) gapCounts.weapons++;
  else if (context.startsWith('artifact') || context.startsWith('artifactSets/')) gapCounts.artifactSets++;
  else if (context.startsWith('material')) gapCounts.materials++;
  else if (context.startsWith('achievementGroup') || context.startsWith('achievementGroups/')) gapCounts.achievementGroups++;
  else if (context.startsWith('gacha ') || context.startsWith('gacha/')) gapCounts.gacha++;
  else if (context.startsWith('skill ')) gapCounts.skills++;
  else if (context.startsWith('passive ')) gapCounts.passives++;
  else if (context.startsWith('constellation ')) gapCounts.constellations++;
  else gapCounts.other++;
}

const tempPath = `${outputPath}.tmp-${process.pid}`;
fs.writeFileSync(tempPath, JSON.stringify(document, null, 2) + '\n');
fs.renameSync(tempPath, outputPath);

if (reportPath) {
  fs.mkdirSync(path.dirname(reportPath), { recursive: true });
  fs.writeFileSync(reportPath, JSON.stringify({
    format: 'genshin-go-official-icon-overrides-report',
    version: 1,
    counts,
    changes,
    changeDetails,
    validated: pending.length,
    probeFailures,
    gapCounts,
    gaps,
  }, null, 2) + '\n');
}

console.log('wrote', outputPath, counts);
console.log(`changes added=${changes.added} updated=${changes.updated} retained=${changes.retained} removed=${changes.removed}`);
console.log(`validated new/changed URLs: ${pending.length} ok=${pending.length - probeFailures.length} failed=${probeFailures.length}`);
const gachaOk = Object.keys(merged.gacha).length;
console.log(`validated gacha splashes: candidates=${gachaCandidates.length} ok=${gachaOk} rejected=${gachaCandidates.length - gachaOk}`);
for (const failure of probeFailures) {
  console.log('  probe-failed', JSON.stringify(failure));
}
for (const gap of gaps.filter((item) => {
  const context = String(item.context || '');
  return !context.startsWith('material ');
})) {
  console.log('  gap', JSON.stringify(gap));
}
console.log('gaps', gaps.length, JSON.stringify(gapCounts));
if (reportPath) console.log('report', reportPath);
