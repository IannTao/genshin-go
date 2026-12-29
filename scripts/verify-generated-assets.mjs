#!/usr/bin/env node
// Verifies the checked-in generated assets without touching them:
// - assets/encyclopedia-v3.json + .deflate: raw-deflate byte equality,
//   sealed trailing SHA-256 checksum, and content invariants.
// - assets/official-icon-overrides.json: JSON shape, HTTPS trusted hosts and
//   supported image extensions matching crates/workbench/src/image_cache.rs;
//   gacha overrides must never equal any character avatar/icon URL.
//
// Usage:
//   node scripts/verify-generated-assets.mjs
//   node scripts/verify-generated-assets.mjs --self-test

import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import zlib from "node:zlib";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const CHECKSUM_MARKER = Buffer.from(',"checksum":"', "utf8");
const TRUSTED_HOST_SUFFIXES = [
  "mihoyo.com",
  "miyoushe.com",
  "hoyoverse.com",
  "hoyolab.com",
  "yuanshen.com",
];
const IMAGE_EXTENSIONS = new Set(["png", "jpg", "jpeg", "gif", "webp"]);
const REQUIRED_OVERRIDE_SECTIONS = [
  "characters",
  "weapons",
  "artifactSets",
  "materials",
  "achievementGroups",
  "enemies",
  "gacha",
  "skills",
  "passives",
  "constellations",
];
const ARTIFACT_ACQUISITION_NOTE = "还圣奥迹获得";

function sha256Hex(bytes) {
  return crypto.createHash("sha256").update(bytes).digest("hex");
}

function trimTrailingNewlines(bytes) {
  let end = bytes.length;
  while (end > 0 && (bytes[end - 1] === 0x0a || bytes[end - 1] === 0x0d)) end--;
  return bytes.subarray(0, end);
}

function isTrustedHost(host) {
  const normalized = host.toLowerCase();
  return TRUSTED_HOST_SUFFIXES.some(
    (suffix) => normalized === suffix || normalized.endsWith(`.${suffix}`),
  );
}

function verifySealedChecksum(plain, errors) {
  const document = trimTrailingNewlines(plain);
  if (document.length < 3 || !document.subarray(-2).equals(Buffer.from('"}', "utf8"))) {
    errors.push("encyclopedia-v3.json 末尾不是封口 JSON（期望以 \"} 结尾）");
    return;
  }
  const markerIndex = document.lastIndexOf(CHECKSUM_MARKER);
  if (markerIndex < 0) {
    errors.push('encyclopedia-v3.json 缺少末尾 checksum 字段（,"checksum":"<sha256>"}）');
    return;
  }
  const checksumEnd = document.length - 2;
  const checksumStart = markerIndex + CHECKSUM_MARKER.length;
  if (checksumStart > checksumEnd) {
    errors.push("encyclopedia-v3.json 末尾 checksum 字段长度异常");
    return;
  }
  const expected = document.subarray(checksumStart, checksumEnd).toString("ascii");
  if (!/^[0-9a-f]{64}$/.test(expected)) {
    errors.push("encyclopedia-v3.json 末尾 checksum 不是 64 位小写十六进制 SHA-256");
    return;
  }
  const payload = Buffer.concat([
    document.subarray(0, markerIndex),
    Buffer.from("}", "utf8"),
  ]);
  const actual = sha256Hex(payload);
  if (actual !== expected) {
    errors.push(
      `encyclopedia-v3.json 末尾 checksum 失配（记录 ${expected}，重算 ${actual}）`,
    );
  }
}

function verifyEncyclopedia(assetsDir, errors, notes) {
  const plainPath = path.join(assetsDir, "encyclopedia-v3.json");
  const deflatePath = `${plainPath}.deflate`;
  let plain;
  let deflated;
  try {
    plain = fs.readFileSync(plainPath);
  } catch (error) {
    errors.push(`无法读取 assets/encyclopedia-v3.json：${error.message}`);
  }
  try {
    deflated = fs.readFileSync(deflatePath);
  } catch (error) {
    errors.push(`无法读取 assets/encyclopedia-v3.json.deflate：${error.message}`);
  }
  if (!plain || !deflated) return;

  try {
    const inflated = zlib.inflateRawSync(deflated);
    if (!inflated.equals(plain)) {
      errors.push(
        `encyclopedia-v3.json.deflate 解压后与 encyclopedia-v3.json 不是逐字节一致（${inflated.length} / ${plain.length} 字节）`,
      );
    }
  } catch (error) {
    errors.push(`encyclopedia-v3.json.deflate 不是合法 raw deflate：${error.message}`);
  }

  verifySealedChecksum(plain, errors);

  // gen 使用 Rust flate2 的 miniz_oxide 后端；Node zlib(level 6) 与其输出并非逐字节一致，
  // 因此这里不伪造 zlib 字节相等断言，而是拒绝明显由 Node zlib 重新压缩的漂移产物。
  // 生成器输出的字节级一致性由 cargo test 中的 deflate_document 回归覆盖。
  try {
    const zlibLevel6 = zlib.deflateRawSync(plain, { level: 6 });
    if (zlibLevel6.equals(deflated)) {
      errors.push(
        "encyclopedia-v3.json.deflate 与 Node zlib(level 6) 输出一致，疑似绕过 genshin-data-gen pack 重新压缩",
      );
    }
  } catch (error) {
    errors.push(`无法用 Node zlib 重压缩校验 encyclopedia-v3.json：${error.message}`);
  }

  let document;
  try {
    document = JSON.parse(plain.toString("utf8"));
  } catch (error) {
    errors.push(`encyclopedia-v3.json 不是合法 JSON：${error.message}`);
    return;
  }
  if (!document || typeof document !== "object" || Array.isArray(document)) {
    errors.push("encyclopedia-v3.json 顶层不是 JSON 对象");
    return;
  }
  if (document.format !== "genshin-go-encyclopedia" || document.version !== 3) {
    errors.push(
      `encyclopedia-v3.json format/version 不符（期望 genshin-go-encyclopedia v3，实际 ${document.format} v${document.version}）`,
    );
  }

  if (!Array.isArray(document.artifactSets)) {
    errors.push("encyclopedia-v3.json 缺少 artifactSets 数组");
  } else {
    const dirty = [];
    for (const set of document.artifactSets) {
      const effect = set?.twoPieceEffect;
      if (typeof effect === "string" && effect.includes(ARTIFACT_ACQUISITION_NOTE)) {
        dirty.push(`${set.key ?? set.id ?? "?"}: twoPieceEffect 含「${ARTIFACT_ACQUISITION_NOTE}」`);
      }
    }
    if (dirty.length) {
      errors.push(`encyclopedia-v3.json 圣遗物 twoPieceEffect 含脏数据 ${dirty.length} 处：${dirty.slice(0, 3).join("；")}`);
    }
  }

  if (!Array.isArray(document.achievements)) {
    errors.push("encyclopedia-v3.json 缺少 achievements 数组");
  } else {
    const missing = [];
    let badType = 0;
    const commissionById = new Map();
    const commissionTrue = [];
    for (const achievement of document.achievements) {
      if (
        !achievement ||
        typeof achievement !== "object" ||
        !Object.prototype.hasOwnProperty.call(achievement, "commission")
      ) {
        missing.push(String(achievement?.id ?? "?"));
      } else if (typeof achievement.commission !== "boolean") {
        badType++;
      } else {
        commissionById.set(achievement.id, achievement.commission);
        if (achievement.commission) commissionTrue.push(achievement.id);
      }
    }
    if (missing.length) {
      errors.push(
        `encyclopedia-v3.json 有 ${missing.length} 条成就缺少 commission 字段（如 ${missing.slice(0, 5).join(", ")}）`,
      );
    }
    if (badType > 0) {
      errors.push(`encyclopedia-v3.json 有 ${badType} 条成就 commission 不是布尔值`);
    }
    if (missing.length === 0 && badType === 0) {
      if (commissionTrue.length !== 81) {
        errors.push(
          `encyclopedia-v3.json 委托成就应为 81 条，实际 ${commissionTrue.length} 条`,
        );
      }
      for (const id of [84054, 84501, 84584]) {
        if (commissionById.get(id) !== true) {
          errors.push(`encyclopedia-v3.json 成就 ${id} 必须标记为委托`);
        }
      }
      for (const id of [80126, 80141, 80159, 81213, 84015, 84053, 84055, 84585]) {
        if (commissionById.get(id) === true) {
          errors.push(`encyclopedia-v3.json 成就 ${id} 不应标记为委托`);
        }
      }
      for (const id of commissionTrue) {
        if (id !== 84054 && !(id >= 84501 && id <= 84584)) {
          errors.push(`encyclopedia-v3.json 成就 ${id} 不在委托成就 ID 表内，不应标记为委托`);
        }
      }
    }
  }

  if (!Array.isArray(document.characters)) {
    errors.push("encyclopedia-v3.json 缺少 characters 数组");
  } else {
    const missing = [];
    const characterDepots = (character) => {
      const depot = character?.skillDepots;
      if (!depot || typeof depot !== "object") return [];
      if (depot.kind === "single") return depot.depot ? [depot.depot] : [];
      if (depot.kind === "traveler") {
        return Array.isArray(depot.depot?.skillDepots)
          ? depot.depot.skillDepots.map((entry) => entry?.skills)
          : [];
      }
      return [];
    };
    for (const character of document.characters) {
      const key = String(character?.key ?? "?");
      if (typeof character?.gachaIconName !== "string" || character.gachaIconName.trim().length === 0) {
        missing.push(`${key}.gachaIconName`);
      }
      const depots = characterDepots(character);
      if (depots.length === 0) missing.push(`${key}.skillDepots`);
      for (const depot of depots) {
        if (!depot || typeof depot !== "object") {
          missing.push(`${key}.skillDepots`);
          continue;
        }
        for (const slot of ["normalAttack", "elementalSkill", "elementalBurst"]) {
          const iconName = depot[slot]?.iconName;
          if (typeof iconName !== "string" || iconName.trim().length === 0) {
            missing.push(`${key}.${slot}.iconName`);
          }
        }
        for (const listKey of ["passives", "constellations"]) {
          const list = depot[listKey];
          if (!Array.isArray(list) || list.length === 0) {
            missing.push(`${key}.${listKey}`);
            continue;
          }
          for (const [index, entry] of list.entries()) {
            const iconName = entry?.iconName;
            if (typeof iconName !== "string" || iconName.trim().length === 0) {
              missing.push(`${key}.${listKey}[${index}].iconName`);
            }
          }
        }
      }
    }
    if (missing.length) {
      errors.push(
        `encyclopedia-v3.json 缺少能力/抽卡图标字段 ${missing.length} 处（如 ${missing.slice(0, 5).join(", ")}）`,
      );
    }
  }

  if (errors.length === 0) {
    notes.push(
      `encyclopedia-v3.json（${plain.length} 字节，deflate ${deflated.length} 字节，checksum、解压字节与内容约束通过）`,
    );
  }
}

function verifyOverrides(assetsDir, errors, notes) {
  const overridesPath = path.join(assetsDir, "official-icon-overrides.json");
  let raw;
  try {
    raw = fs.readFileSync(overridesPath, "utf8");
  } catch (error) {
    errors.push(`无法读取 assets/official-icon-overrides.json：${error.message}`);
    return;
  }
  let document;
  try {
    document = JSON.parse(raw);
  } catch (error) {
    errors.push(`official-icon-overrides.json 不是合法 JSON：${error.message}`);
    return;
  }
  if (!document || typeof document !== "object" || Array.isArray(document)) {
    errors.push("official-icon-overrides.json 顶层不是 JSON 对象");
    return;
  }
  if (document.format !== "genshin-go-official-icon-overrides") {
    errors.push(
      `official-icon-overrides.json format 不符（期望 genshin-go-official-icon-overrides，实际 ${document.format}）`,
    );
  }
  for (const section of REQUIRED_OVERRIDE_SECTIONS) {
    if (!document[section] || typeof document[section] !== "object" || Array.isArray(document[section])) {
      errors.push(`official-icon-overrides.json 缺少对象分区 ${section}`);
    }
  }
  let entries = 0;
  const metadataKeys = new Set(["format", "version", "source", "checksum"]);
  for (const [section, map] of Object.entries(document)) {
    if (metadataKeys.has(section)) continue;
    if (!map || typeof map !== "object" || Array.isArray(map)) {
      errors.push(`official-icon-overrides.json 分区 ${section} 不是对象`);
      continue;
    }
    for (const [key, url] of Object.entries(map)) {
      entries++;
      if (typeof url !== "string" || url.trim().length === 0) {
        errors.push(`official-icon-overrides.json ${section}/${key} URL 不是非空字符串`);
        continue;
      }
      let parsed;
      try {
        parsed = new URL(url);
      } catch {
        errors.push(`official-icon-overrides.json ${section}/${key} 不是合法 URL：${url}`);
        continue;
      }
      if (parsed.protocol !== "https:") {
        errors.push(`official-icon-overrides.json ${section}/${key} 必须使用 HTTPS：${url}`);
        continue;
      }
      if (!parsed.hostname || !isTrustedHost(parsed.hostname)) {
        errors.push(`official-icon-overrides.json ${section}/${key} 主机不在官方信任列表：${parsed.hostname}`);
        continue;
      }
      const extension = path.posix.extname(parsed.pathname).slice(1).toLowerCase();
      if (!IMAGE_EXTENSIONS.has(extension)) {
        errors.push(`official-icon-overrides.json ${section}/${key} 不是受支持的图片扩展名：${url}`);
      }
    }
  }

  // Gacha splash art must be the official splash illustration, never the
  // character avatar/icon URL (either the official game-record CDN avatar or
  // an official HoYoWiki character icon override).
  if (document.gacha && typeof document.gacha === "object" && !Array.isArray(document.gacha)) {
    const avatarUrls = new Set();
    if (document.characters && typeof document.characters === "object" && !Array.isArray(document.characters)) {
      for (const url of Object.values(document.characters)) {
        if (typeof url === "string" && url.trim()) avatarUrls.add(url.trim());
      }
    }
    try {
      const encyclopedia = JSON.parse(
        fs.readFileSync(path.join(assetsDir, "encyclopedia-v3.json"), "utf8"),
      );
      for (const character of encyclopedia?.characters ?? []) {
        if (typeof character?.iconUrl === "string" && character.iconUrl.trim()) {
          avatarUrls.add(character.iconUrl.trim());
        }
        if (typeof character?.iconName === "string" && character.iconName.trim()) {
          avatarUrls.add(
            `https://upload-os-bbs.mihoyo.com/game_record/genshin/character_icon/${character.iconName.trim()}.png`,
          );
        }
      }
    } catch {
      // Encyclopedia readability is reported by verifyEncyclopedia; skip the extra audit here.
    }
    for (const [key, url] of Object.entries(document.gacha)) {
      if (typeof url === "string" && avatarUrls.has(url.trim())) {
        errors.push(`official-icon-overrides.json gacha/${key} 不得等于角色头像/角色图标 URL：${url}`);
      }
    }
  }
  if (errors.length === 0) {
    notes.push(`official-icon-overrides.json（${entries} 条覆盖 URL 均为官方信任主机 HTTPS 图片，gacha 均非头像）`);
  }
}

function verifyAssetsDir(assetsDir) {
  const errors = [];
  const notes = [];
  verifyEncyclopedia(assetsDir, errors, notes);
  verifyOverrides(assetsDir, errors, notes);
  return { errors, notes };
}

function sealDocument(object) {
  const payload = Buffer.from(JSON.stringify(object), "utf8");
  const checksum = sha256Hex(payload);
  const document = Buffer.concat([
    payload.subarray(0, payload.length - 1),
    Buffer.from(`,"checksum":"${checksum}"}`, "utf8"),
  ]);
  return document;
}

function storedRawDeflate(plain) {
  if (plain.length > 0xffff) throw new Error("selftest fixture too large for stored raw deflate");
  const out = Buffer.alloc(5 + plain.length);
  out[0] = 0x01; // BFINAL=1, BTYPE=00 (stored)
  out.writeUInt16LE(plain.length, 1);
  out.writeUInt16LE(~plain.length & 0xffff, 3);
  plain.copy(out, 5);
  return out;
}

function runSelfTest() {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "gg-generated-assets-selftest-"));
  const commissionTrueIds = [
    84054,
    ...Array.from({ length: 84 }, (_, index) => 84501 + index).filter(
      (id) => ![84511, 84517, 84521, 84577].includes(id),
    ),
  ];
  const baseAchievements = [
    ...commissionTrueIds.map((id) => ({ id, commission: true })),
    ...[80126, 80141, 80159, 81213, 84015, 84053, 84055].map((id) => ({
      id,
      commission: false,
    })),
    { id: 1, commission: false },
  ];
  const baseEncyclopedia = {
    format: "genshin-go-encyclopedia",
    version: 3,
    artifactSets: [{ key: "ExampleSet", twoPieceEffect: "攻击力提高18%。" }],
    achievements: baseAchievements,
    characters: [
      {
        key: "Example",
        gachaIconName: "UI_Gacha_AvatarImg_Example",
        skillDepots: {
          kind: "single",
          depot: {
            normalAttack: { iconName: "Skill_A_01" },
            elementalSkill: { iconName: "Skill_S_Example_01" },
            elementalBurst: { iconName: "Skill_E_Example_01" },
            passives: [{ iconName: "UI_Talent_Inherent_Example" }],
            constellations: [{ level: 1, iconName: "UI_Talent_Example_1" }],
          },
        },
      },
    ],
  };
  const baseOverrides = {
    format: "genshin-go-official-icon-overrides",
    version: 2,
    characters: {
      Example: "https://upload-os-bbs.mihoyo.com/game_record/genshin/character_icon/Example.png",
    },
    weapons: {},
    artifactSets: {},
    materials: {},
    achievementGroups: {
      "0": "https://act-webstatic.hoyoverse.com/example/group.png",
    },
    enemies: {
      "20010101": "https://bbs.hoyolab.com/hoyowiki/picture/enemy/Example.png",
    },
    gacha: {},
    skills: {},
    passives: {},
    constellations: {},
  };
  const failures = [];
  let passed = 0;

  function writeFixture(encyclopedia, overrides, options = {}) {
    const dir = fs.mkdtempSync(path.join(root, "case-"));
    const document =
      options.plain ??
      sealDocument(encyclopedia ?? baseEncyclopedia);
    const deflated =
      options.deflated ?? storedRawDeflate(document);
    fs.writeFileSync(path.join(dir, "encyclopedia-v3.json"), document);
    fs.writeFileSync(path.join(dir, "encyclopedia-v3.json.deflate"), deflated);
    fs.writeFileSync(
      path.join(dir, "official-icon-overrides.json"),
      options.overridesRaw ?? JSON.stringify(overrides ?? baseOverrides),
    );
    return dir;
  }

  function expectCase(name, buildDir, expectedErrorPattern) {
    const dir = buildDir();
    const { errors } = verifyAssetsDir(dir);
    const ok =
      expectedErrorPattern === null
        ? errors.length === 0
        : errors.some((message) => expectedErrorPattern.test(message));
    if (ok) {
      passed++;
    } else {
      failures.push(
        `${name}：期望 ${expectedErrorPattern ?? "通过"}，实际 ${errors.length === 0 ? "通过" : errors.join(" | ")}`,
      );
    }
  }

  try {
    expectCase("基准合成资产通过", () => writeFixture(), null);

    expectCase(
      "仅篡改 JSON 字节",
      () => {
        const document = Buffer.from(sealDocument(baseEncyclopedia));
        const tampered = Buffer.from(document);
        tampered[tampered.indexOf(Buffer.from("攻击力"))] ^= 0x01;
        return writeFixture(null, null, {
          plain: tampered,
          deflated: storedRawDeflate(document),
        });
      },
      /不是逐字节一致/,
    );

    expectCase(
      "篡改 .deflate 字节",
      () => {
        const dir = writeFixture();
        fs.writeFileSync(path.join(dir, "encyclopedia-v3.json.deflate"), Buffer.from([0xff, 0x00, 0x01]));
        return dir;
      },
      /raw deflate/,
    );

    expectCase(
      "使用 Node zlib 重新压缩 .deflate",
      () => {
        const document = sealDocument(baseEncyclopedia);
        return writeFixture(null, null, {
          plain: document,
          deflated: zlib.deflateRawSync(document, { level: 6 }),
        });
      },
      /Node zlib/,
    );

    expectCase(
      "篡改末尾 checksum",
      () => {
        const document = Buffer.from(sealDocument(baseEncyclopedia).toString("utf8"));
        const last = document.length - 3;
        document[last] = document[last] === 0x61 ? 0x62 : 0x61;
        return writeFixture(null, null, {
          plain: document,
          deflated: storedRawDeflate(document),
        });
      },
      /checksum 失配/,
    );

    expectCase(
      "缺少末尾 checksum",
      () => {
        const document = Buffer.from(JSON.stringify(baseEncyclopedia), "utf8");
        return writeFixture(null, null, {
          plain: document,
          deflated: storedRawDeflate(document),
        });
      },
      /末尾不是封口 JSON|缺少末尾 checksum|checksum 字段/,
    );

    expectCase(
      "覆盖表使用非白名单主机",
      () => {
        const overrides = structuredClone(baseOverrides);
        overrides.enemies["20010101"] = "https://evil.example/enemy.png";
        return writeFixture(null, overrides);
      },
      /不在官方信任列表/,
    );

    expectCase(
      "覆盖表缺少新增图标分区",
      () => {
        const overrides = structuredClone(baseOverrides);
        delete overrides.skills;
        return writeFixture(null, overrides);
      },
      /缺少对象分区 skills/,
    );

    expectCase(
      "覆盖表使用 HTTP",
      () => {
        const overrides = structuredClone(baseOverrides);
        overrides.achievementGroups["0"] = "http://act-webstatic.hoyoverse.com/group.png";
        return writeFixture(null, overrides);
      },
      /必须使用 HTTPS/,
    );

    expectCase(
      "覆盖表使用非图片扩展名",
      () => {
        const overrides = structuredClone(baseOverrides);
        overrides.characters.Example = "https://upload-os-bbs.mihoyo.com/a.bmp";
        return writeFixture(null, overrides);
      },
      /图片扩展名/,
    );

    expectCase(
      "覆盖表不是合法 JSON",
      () => writeFixture(null, null, { overridesRaw: "{" }),
      /不是合法 JSON/,
    );

    expectCase(
      "gacha 覆盖等于角色头像覆盖",
      () => {
        const overrides = structuredClone(baseOverrides);
        overrides.gacha.Example = overrides.characters.Example;
        return writeFixture(null, overrides);
      },
      /gacha\/Example 不得等于角色头像\/角色图标 URL/,
    );

    expectCase(
      "gacha 覆盖等于 game-record 默认头像",
      () => {
        const encyclopedia = structuredClone(baseEncyclopedia);
        encyclopedia.characters[0].iconName = "UI_AvatarIcon_Example";
        const overrides = structuredClone(baseOverrides);
        overrides.gacha.Example =
          "https://upload-os-bbs.mihoyo.com/game_record/genshin/character_icon/UI_AvatarIcon_Example.png";
        return writeFixture(encyclopedia, overrides);
      },
      /gacha\/Example 不得等于角色头像\/角色图标 URL/,
    );

    expectCase(
      "圣遗物 twoPieceEffect 含还圣奥迹获得脏数据",
      () => {
        const encyclopedia = structuredClone(baseEncyclopedia);
        encyclopedia.artifactSets[0].twoPieceEffect = "还圣奥迹获得";
        return writeFixture(encyclopedia);
      },
      /还圣奥迹获得/,
    );

    expectCase(
      "成就缺少 commission 字段",
      () => {
        const encyclopedia = structuredClone(baseEncyclopedia);
        encyclopedia.achievements[0] = { id: 1 };
        return writeFixture(encyclopedia);
      },
      /缺少 commission/,
    );

    expectCase(
      "成就 commission 非布尔值",
      () => {
        const encyclopedia = structuredClone(baseEncyclopedia);
        encyclopedia.achievements[0].commission = "no";
        return writeFixture(encyclopedia);
      },
      /commission 不是布尔值/,
    );

    expectCase(
      "委托成就数量不足",
      () => {
        const encyclopedia = structuredClone(baseEncyclopedia);
        encyclopedia.achievements.find((entry) => entry.id === 84054).commission = false;
        return writeFixture(encyclopedia);
      },
      /委托成就应为 81 条/,
    );

    expectCase(
      "错误标记非委托成就为 true",
      () => {
        const encyclopedia = structuredClone(baseEncyclopedia);
        encyclopedia.achievements.find((entry) => entry.id === 80126).commission = true;
        return writeFixture(encyclopedia);
      },
      /80126 不应标记为委托/,
    );

    expectCase(
      "角色缺少战斗技能 iconName",
      () => {
        const encyclopedia = structuredClone(baseEncyclopedia);
        encyclopedia.characters[0].skillDepots.depot.normalAttack.iconName = "";
        return writeFixture(encyclopedia);
      },
      /缺少能力\/抽卡图标字段/,
    );

    expectCase(
      "角色缺少 gachaIconName",
      () => {
        const encyclopedia = structuredClone(baseEncyclopedia);
        delete encyclopedia.characters[0].gachaIconName;
        return writeFixture(encyclopedia);
      },
      /缺少能力\/抽卡图标字段/,
    );
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }

  if (failures.length > 0) {
    for (const failure of failures) console.error(`自测失败：${failure}`);
    console.error(`生成资产可复现校验自测失败：${passed} 通过，${failures.length} 失败`);
    process.exitCode = 1;
    return;
  }
  console.log(`生成资产可复现校验自测通过（${passed} 项正反例）`);
}

const selfTest = process.argv.includes("--self-test");
if (selfTest) {
  runSelfTest();
} else {
  const assetsDir = path.join(repoRoot, "assets");
  const { errors, notes } = verifyAssetsDir(assetsDir);
  if (errors.length > 0) {
    for (const error of errors) console.error(`生成资产校验失败：${error}`);
    process.exitCode = 1;
  } else {
    for (const note of notes) console.log(`生成资产校验通过：${note}`);
  }
}
