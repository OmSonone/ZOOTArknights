#!/usr/bin/env node
/**
 * Compiles official Arknights raw JSON tables (`cn/gamedata/excel` + `en/gamedata/excel`)
 * directly into ZOOT's compact schema (`operators.json`, `items.json`, `skins.json`, `factions.json`),
 * removing any dependency on `ak-roster` / Krooster.
 */
import fs from "node:fs";
import path from "node:path";

const CLASS_BY_PROFESSION = {
  PIONEER: "Vanguard",
  WARRIOR: "Guard",
  TANK: "Defender",
  SNIPER: "Sniper",
  CASTER: "Caster",
  MEDIC: "Medic",
  SUPPORT: "Supporter",
  SPECIAL: "Specialist",
};

const WORKSHOP_FIXED_GOLD = {
  // Official `building_data.json` workshop formulas already include `goldCost`.
};

const SHOP_RECIPES = {
  // Purchase Certificate Store costs (4006 = Purchase Certificate)
  "32001": { ingredients: [{ id: "4006", quantity: 90 }], yield: 1 },
  mod_unlock_token: { ingredients: [{ id: "4006", quantity: 120 }], yield: 1 },
};

function readJson(filePath) {
  return JSON.parse(fs.readFileSync(filePath, "utf8"));
}

function parseRarity(rawRarity) {
  if (typeof rawRarity === "number") {
    return rawRarity <= 5 ? rawRarity + 1 : rawRarity;
  }
  const m = String(rawRarity ?? "").match(/(\d+)/);
  if (m) return Number(m[1]);
  return 1;
}

function asArray(val) {
  return Array.isArray(val) ? val : [];
}

function mapCosts(list) {
  return asArray(list)
    .filter((entry) => entry && entry.id && entry.count > 0)
    .map((entry) => ({
      id: String(entry.id),
      quantity: Number(entry.count),
    }));
}

function dedupe(arr) {
  const out = [];
  const seen = new Set();
  for (const v of arr) {
    if (v && !seen.has(v)) {
      seen.add(v);
      out.push(v);
    }
  }
  return out;
}

function extractFactions(charObj) {
  return dedupe([charObj.teamId, charObj.groupId, charObj.nationId].filter(Boolean));
}

function extractHiddenFactions(charObj) {
  if (!Array.isArray(charObj.subPower)) return undefined;
  const hidden = dedupe(
    charObj.subPower.flatMap((sp) => [sp?.teamId, sp?.groupId, sp?.nationId].filter(Boolean)),
  );
  return hidden.length > 0 ? hidden : undefined;
}

function parseRecruitNames(gachaTable) {
  const detail = String(gachaTable?.recruitDetail ?? "");
  let clean = detail;
  let prev;
  do {
    prev = clean;
    clean = clean.replace(/<[^>]+>/g, "");
  } while (clean !== prev);
  clean = clean.replace(/[<>]/g, "");
  const names = new Set();
  for (const line of clean.split(/\r?\n/)) {
    if (!line.includes("/") && !line.includes("★")) {
      // Skip informational paragraphs
      continue;
    }
    const stripped = line.replace(/^★+\s*/, "");
    for (const part of stripped.split(/\s*\/\s*/)) {
      const n = part.trim();
      if (n && !n.startsWith("All Possible") && !n.startsWith("Recruit")) {
        names.add(n);
      }
    }
  }
  return names;
}

function loadOverrides(overridesPath) {
  if (overridesPath && fs.existsSync(overridesPath)) {
    return readJson(overridesPath);
  }
  return {
    cnNameOverrides: {},
    kernelOperators: [],
    limitedOperators: [],
    manualPools: {},
  };
}

export function compileGameData(rawRoot, overrides = {}) {
  const enExcel = path.join(rawRoot, "en", "gamedata", "excel");
  const cnExcel = path.join(rawRoot, "cn", "gamedata", "excel");

  const cnChars = readJson(path.join(cnExcel, "character_table.json"));
  const enChars = readJson(path.join(enExcel, "character_table.json"));
  const cnPatch = readJson(path.join(cnExcel, "char_patch_table.json"));
  const enPatch = readJson(path.join(enExcel, "char_patch_table.json"));
  const cnSkills = readJson(path.join(cnExcel, "skill_table.json"));
  const enSkills = readJson(path.join(enExcel, "skill_table.json"));
  const enItems = readJson(path.join(enExcel, "item_table.json")).items;
  const cnItems = readJson(path.join(cnExcel, "item_table.json")).items;
  const enBuilding = readJson(path.join(enExcel, "building_data.json"));
  const cnBuilding = readJson(path.join(cnExcel, "building_data.json"));
  const cnSkins = readJson(path.join(cnExcel, "skin_table.json")).charSkins;
  const enSkins = readJson(path.join(enExcel, "skin_table.json")).charSkins;
  const cnEquip = readJson(path.join(cnExcel, "uniequip_table.json"));
  const enEquip = readJson(path.join(enExcel, "uniequip_table.json"));
  const cnTeams = readJson(path.join(cnExcel, "handbook_team_table.json"));
  const enTeams = readJson(path.join(enExcel, "handbook_team_table.json"));
  const enConst = readJson(path.join(enExcel, "gamedata_const.json"));
  const cnConst = readJson(path.join(cnExcel, "gamedata_const.json"));
  const enGacha = readJson(path.join(enExcel, "gacha_table.json"));
  const cnGacha = readJson(path.join(cnExcel, "gacha_table.json"));

  const evolveGoldCost = enConst.evolveGoldCost ?? cnConst.evolveGoldCost;
  const cnNameOverrides = overrides.cnNameOverrides ?? {};
  const kernelSeed = new Set(overrides.kernelOperators ?? []);
  const limitedSeed = new Set(overrides.limitedOperators ?? []);
  const manualPools = overrides.manualPools ?? {};

  // 1. Factions
  const factions = {};
  const teamKeys = dedupe([...Object.keys(cnTeams), ...Object.keys(enTeams)]);
  teamKeys.sort((a, b) => {
    const ao = (enTeams[a] ?? cnTeams[a])?.orderNum ?? 9999;
    const bo = (enTeams[b] ?? cnTeams[b])?.orderNum ?? 9999;
    return ao - bo;
  });
  for (const key of teamKeys) {
    const raw = enTeams[key] ?? cnTeams[key];
    if (!raw) continue;
    factions[key] = {
      powerName: raw.powerName,
      powerCode: raw.powerCode,
      powerLevel: Number(raw.powerLevel ?? 0),
      isRaw: Boolean(raw.isRaw),
      sortId: Number(raw.orderNum ?? 0),
    };
  }

  // 2. Items + Crafting / Manufacturing / Shop recipes
  const recipeByItem = new Map();
  for (const formula of [
    ...Object.values(cnBuilding.workshopFormulas ?? {}),
    ...Object.values(enBuilding.workshopFormulas ?? {}),
    ...Object.values(cnBuilding.manufactFormulas ?? {}),
    ...Object.values(enBuilding.manufactFormulas ?? {}),
  ]) {
    if (!formula?.itemId || !Array.isArray(formula.costs) || formula.costs.length === 0) continue;
    const ingredients = [];
    const goldCost = Number(formula.goldCost ?? WORKSHOP_FIXED_GOLD[formula.itemId] ?? 0);
    if (goldCost > 0) {
      ingredients.push({ id: "4001", quantity: goldCost });
    }
    for (const c of formula.costs) {
      if (c?.id && c.count > 0) {
        ingredients.push({ id: String(c.id), quantity: Number(c.count) });
      }
    }
    recipeByItem.set(String(formula.itemId), {
      ingredients,
      yield: Number(formula.count ?? 1),
    });
  }
  for (const [id, shopRecipe] of Object.entries(SHOP_RECIPES)) {
    recipeByItem.set(id, shopRecipe);
  }

  const rawItemsMerged = { ...cnItems, ...enItems };
  const items = {};
  const itemIds = Object.keys(rawItemsMerged).filter((id) => {
    const it = rawItemsMerged[id];
    if (!it) return false;
    if (id === "4001" || id === "4006") return true;
    if (id.startsWith("mod_")) return true;
    if (it.itemType === "CARD_EXP") return true;
    return (
      it.classifyType === "MATERIAL" &&
      it.itemType === "MATERIAL" &&
      /^\d+$/.test(id) &&
      !it.hideInItemGet &&
      Number(it.sortId ?? 0) > 0
    );
  });
  itemIds.sort((a, b) => Number(rawItemsMerged[a].sortId ?? 0) - Number(rawItemsMerged[b].sortId ?? 0));
  for (const id of itemIds) {
    const it = enItems[id] ?? cnItems[id];
    const entry = {
      id,
      name: it.name,
      iconId: it.iconId,
      tier: parseRarity(it.rarity),
      sortId: Number(it.sortId ?? 0),
    };
    const recipe = recipeByItem.get(id);
    if (recipe) {
      entry.ingredients = recipe.ingredients;
      entry.yield = recipe.yield;
    }
    items[id] = entry;
  }
  items.EXP = {
    id: "EXP",
    name: "Operator EXP",
    iconId: "EXP_PLAYER",
    tier: 4,
    sortId: 70000,
  };

  // 3. Collect Gacha & Recruitment hints
  const enRecruitNames = parseRecruitNames(enGacha);
  const cnRecruitNames = parseRecruitNames(cnGacha);
  const enClassicSet = new Set(kernelSeed);
  const cnClassicSet = new Set(kernelSeed);
  for (const p of asArray(enGacha.gachaPoolClient)) {
    if (String(p.gachaRuleType).includes("CLASSIC") && p.dynMeta) {
      if (p.dynMeta.main6RarityCharId) enClassicSet.add(p.dynMeta.main6RarityCharId);
      if (p.dynMeta.sub6RarityCharId) enClassicSet.add(p.dynMeta.sub6RarityCharId);
      for (const id of asArray(p.dynMeta.rare5CharList)) enClassicSet.add(id);
    }
  }
  for (const p of asArray(cnGacha.gachaPoolClient)) {
    if (String(p.gachaRuleType).includes("CLASSIC") && p.dynMeta) {
      if (p.dynMeta.main6RarityCharId) cnClassicSet.add(p.dynMeta.main6RarityCharId);
      if (p.dynMeta.sub6RarityCharId) cnClassicSet.add(p.dynMeta.sub6RarityCharId);
      for (const id of asArray(p.dynMeta.rare5CharList)) cnClassicSet.add(id);
    }
  }

  // Merge character_table + patchChars (e.g. Amiya Guard / Medic)
  const cnAllChars = { ...cnChars, ...(cnPatch.patchChars ?? {}) };
  const enAllChars = { ...enChars, ...(enPatch.patchChars ?? {}) };
  const subProfEn = enEquip.subProfDict ?? {};
  const subProfCn = cnEquip.subProfDict ?? {};

  const operators = {};
  for (const opId of Object.keys(cnAllChars)) {
    const cnOp = cnAllChars[opId];
    const enOp = enAllChars[opId];
    if (!cnOp || cnOp.isNotObtainable) continue;
    const profClass = CLASS_BY_PROFESSION[cnOp.profession];
    if (!profClass) continue;

    const primary = enOp ?? cnOp;
    const isCnOnly = !enOp;
    const rarity = parseRarity(cnOp.rarity);
    const displayName =
      opId === "char_1001_amiya2"
        ? "Amiya (Guard)"
        : opId === "char_1037_amiya3"
          ? "Amiya (Medic)"
          : enOp?.name ?? cnNameOverrides[opId] ?? cnOp.name;

    const subId = cnOp.subProfessionId;
    const subName =
      subProfEn[subId]?.subProfessionName ?? subProfCn[subId]?.subProfessionName ?? subId;

    const eliteLevels = asArray(cnOp.phases)
      .slice(1)
      .map((phase, idx) => {
        const eliteLevel = idx + 1;
        const evolveCosts = mapCosts(phase?.evolveCost);
        const gold =
          evolveCosts.length > 0 || rarity === 3
            ? Number(evolveGoldCost?.[rarity - 1]?.[idx] ?? 0)
            : 0;
        const ingredients = [];
        if (gold > 0) ingredients.push({ id: "4001", quantity: gold });
        ingredients.push(...evolveCosts);
        return {
          eliteLevel,
          ingredients,
          name: `Elite ${eliteLevel}`,
          category: 0,
        };
      });

    const skillLevels = asArray(cnOp.allSkillLvlup).map((lvl, idx) => ({
      skillLevel: idx + 2,
      ingredients: mapCosts(lvl?.lvlUpCost),
      name: `Skill Level ${idx + 2}`,
      category: 2,
    }));

    const rawSkills = asArray(primary.skills ?? cnOp.skills);
    const skillData = rawSkills.map((sk, sIdx) => {
      const skInfo = enSkills[sk.skillId] ?? cnSkills[sk.skillId];
      const masteries = asArray(sk.levelUpCostCond).map((m, mIdx) => ({
        masteryLevel: mIdx + 1,
        ingredients: mapCosts(m?.levelUpCost),
        name: `Skill ${sIdx + 1} Mastery ${mIdx + 1}`,
        category: 1,
      }));
      return {
        skillId: sk.skillId,
        iconId: skInfo?.iconId ?? null,
        skillName: skInfo?.levels?.[0]?.name ?? sk.skillId,
        masteries,
      };
    });

    const cnModIds = asArray(cnEquip.charEquip?.[opId]);
    const enModIds = asArray(enEquip.charEquip?.[opId]);
    const modIds = dedupe([...enModIds, ...cnModIds]);
    const moduleData = [];
    for (const eqId of modIds) {
      const eq = enEquip.equipDict?.[eqId] ?? cnEquip.equipDict?.[eqId];
      if (!eq || eq.typeName1 === "ORIGINAL") continue;
      const itemCost = eq.itemCost ?? {};
      const stageKeys = Object.keys(itemCost)
        .map((k) => Number(k))
        .filter((n) => Number.isFinite(n) && n > 0)
        .sort((a, b) => a - b);
      if (stageKeys.length === 0) continue;
      const typeName = eq.typeName2 ? `${eq.typeName1}-${eq.typeName2}` : eq.typeName1;
      moduleData.push({
        moduleName: eq.uniEquipName,
        moduleId: eq.uniEquipId ?? eqId,
        typeName,
        stages: stageKeys.map((lv) => ({
          moduleLevel: lv,
          ingredients: mapCosts(itemCost[String(lv)]),
          name: `Module ${typeName} Stage ${lv}`,
          category: 3,
        })),
        isCnOnly: !enEquip.equipDict?.[eqId],
      });
    }

    const potentials = asArray(primary.potentialRanks ?? cnOp.potentialRanks).map((pr) =>
      String(pr?.description ?? ""),
    );

    const pools = (() => {
      if (Array.isArray(manualPools[opId])) return [...manualPools[opId]];
      const set = new Set();
      const approach = String(primary.itemObtainApproach ?? cnOp.itemObtainApproach ?? "");
      const isFree =
        opId.startsWith("char_1001_amiya") ||
        opId.startsWith("char_1037_amiya") ||
        (approach !== "" && (!approach.includes("Headhunting") && !approach.includes("寻访"))) ||
        approach.includes("Pinboard") ||
        approach.includes("见习任务");
      if (isFree) set.add("Free");
      if (enRecruitNames.has(displayName) || cnRecruitNames.has(cnOp.name)) {
        set.add("Recruitment");
      }
      if (limitedSeed.has(opId)) set.add("Limited");
      if (enClassicSet.has(opId)) set.add("Kernel");
      if (cnClassicSet.has(opId)) set.add("Kernel CN");
      if (!isFree && !limitedSeed.has(opId) && !enClassicSet.has(opId) && !cnClassicSet.has(opId)) {
        set.add("Standard");
      }
      return [...set];
    })();

    const opOut = {
      id: opId,
      name: displayName,
      cnName: cnOp.name,
      rarity,
      class: profClass,
      branch: { id: subId, name: subName },
      isCnOnly,
      factions: extractFactions(cnOp),
      pools,
      skillData,
      moduleData,
      potentials,
      skillLevels,
      eliteLevels,
    };
    const hidden = extractHiddenFactions(cnOp);
    if (hidden) opOut.factionsHidden = hidden;

    operators[opId] = opOut;
  }

  // 4. Skins grouped per operator id
  const skins = {};
  const mergedSkins = { ...cnSkins, ...enSkins };
  for (const [skinId, rawSkin] of Object.entries(mergedSkins)) {
    if (!rawSkin || !rawSkin.charId) continue;
    const ownerId = rawSkin.tmplId ?? rawSkin.charId;
    if (!operators[ownerId]) continue;
    const enDisp = enSkins[skinId]?.displaySkin;
    const cnDisp = cnSkins[skinId]?.displaySkin;
    const sortId = Number(cnDisp?.sortId ?? enDisp?.sortId ?? rawSkin.displaySkin?.sortId ?? 0);
    const entry = {
      skinId,
      skinName: enDisp?.skinName ?? cnDisp?.skinName ?? rawSkin.displaySkin?.skinName ?? null,
      avatarId: rawSkin.avatarId,
      sortId,
    };
    if (!skins[ownerId]) skins[ownerId] = [];
    skins[ownerId].push(entry);
  }
  for (const list of Object.values(skins)) {
    list.sort((a, b) => a.sortId - b.sortId);
  }

  return { operators, items, skins, factions };
}

// CLI entrypoint: `node tools/compile-data.mjs --raw <dir> --out <dir> [--overrides <file>]`
if (process.argv[1] && (import.meta.url === `file://${process.argv[1].replace(/\\/g, "/")}` || process.argv[1].endsWith("compile-data.mjs"))) {
  const args = process.argv.slice(2);
  const getArg = (flag, fallback) => {
    const i = args.indexOf(flag);
    return i >= 0 && args[i + 1] ? args[i + 1] : fallback;
  };
  const rawDir = getArg("--raw", null);
  const outDir = getArg("--out", path.resolve(import.meta.dirname, "../data"));
  const overridesPath = getArg(
    "--overrides",
    path.resolve(import.meta.dirname, "metadata-overrides.json"),
  );
  if (rawDir) {
    const result = compileGameData(rawDir, loadOverrides(overridesPath));
    fs.mkdirSync(outDir, { recursive: true });
    for (const [key, obj] of Object.entries(result)) {
      fs.writeFileSync(path.join(outDir, `${key}.json`), JSON.stringify(obj, null, 2) + "\n");
    }
    console.log(
      `Compiled ${Object.keys(result.operators).length} operators, ${Object.keys(result.items).length} items, ${Object.keys(result.skins).length} skin lists, ${Object.keys(result.factions).length} factions -> ${outDir}`,
    );
  }
}
