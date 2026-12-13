#!/usr/bin/env python3
"""
Extracts WebP avatars, item icons, skill icons, module icons, class/subclass icons,
and rank/elite/potential assets directly from official Yostar & Hypergryph
hot-update Unity AssetBundles (handling Arknights PKZIP + LZ4AK compression).

Usage:
  python tools/extract-sprites.py --out .cache/game-assets --only-needed
"""

from __future__ import annotations

import argparse
import io
import json
import re
import sys
import urllib.request
import zipfile
from pathlib import Path

try:
    import UnityPy
    from UnityPy.enums import CompressionFlags
    from UnityPy.helpers import CompressionHelper
except ImportError as exc:
    sys.exit(
        f"Missing dependencies ({exc}). Install with: pip install -r tools/requirements.txt"
    )


USER_AGENT = "Dalvik/2.1.0 (Linux; U; Android 11; KB2000 Build/RP1A.201005.001)"

NETWORK_CONFIGS = {
    "en": "https://ak-conf.arknights.global/config/prod/official/network_config",
    "cn": "https://ak-conf.hypergryph.com/config/prod/official/network_config",
}

CLASS_MAP = {
    "icon_pioneer": "vanguard",
    "icon_warrior": "guard",
    "icon_tank": "defender",
    "icon_sniper": "sniper",
    "icon_caster": "caster",
    "icon_medic": "medic",
    "icon_support": "supporter",
    "icon_special": "specialist",
}


def decompress_lz4ak(src: bytes, uncompressed_size: int) -> bytes:
    """Decompress Arknights custom LZ4AK block streams (swapped token nibbles + BE offset)."""
    out = bytearray()
    ip = 0
    end = len(src)
    while ip < end:
        token = src[ip]
        ip += 1
        lit_len = token & 0x0F
        match_len = (token >> 4) & 0x0F
        if lit_len == 0x0F:
            while ip < end:
                b = src[ip]
                ip += 1
                lit_len += b
                if b != 0xFF:
                    break
        out.extend(src[ip : ip + lit_len])
        ip += lit_len
        if ip >= end:
            break
        offset = (src[ip] << 8) | src[ip + 1]
        ip += 2
        if match_len == 0x0F:
            while ip < end:
                b = src[ip]
                ip += 1
                match_len += b
                if b != 0xFF:
                    break
        start = len(out) - offset
        for i in range(match_len + 4):
            out.append(out[start + i])
    return bytes(out[:uncompressed_size])


CompressionHelper.DECOMPRESSION_MAP[CompressionFlags.LZHAM] = decompress_lz4ak


def fetch_json(url: str) -> dict:
    req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    with urllib.request.urlopen(req, timeout=25) as resp:
        return json.loads(resp.read().decode("utf-8"))


def fetch_bytes(url: str) -> bytes:
    req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    with urllib.request.urlopen(req, timeout=60) as resp:
        return resp.read()


def get_asset_manifest(region: str) -> tuple[str, list[dict]]:
    conf = fetch_json(NETWORK_CONFIGS[region])
    content = json.loads(conf["content"])
    net = content["configs"][content["funcVer"]]["network"]
    hu = str(net["hu"]).rstrip("/")
    hv = str(net["hv"]).replace("{0}", "Android")
    ver = fetch_json(hv)
    res_version = ver["resVersion"]
    asset_base = f"{hu}/Android/assets/{res_version}"
    hot = fetch_json(f"{asset_base}/hot_update_list.json")
    return asset_base, hot.get("abInfos", [])


def bundle_dat_name(ab_name: str) -> str:
    stem = ab_name.rsplit(".", 1)[0]
    return re.sub(r"[/#]", "_", stem) + ".dat"


def build_needed_sets(data_dir: Path) -> dict[str, set[str]]:
    needed: dict[str, set[str]] = {
        "avatars": set(),
        "items": {"EXP_PLAYER"},
        "skills": set(),
        "equip_img": set(),
        "equip_type": set(),
        "subclass": set(),
    }
    ops_path = data_dir / "operators.json"
    items_path = data_dir / "items.json"
    skins_path = data_dir / "skins.json"

    if ops_path.is_file():
        ops = json.loads(ops_path.read_text(encoding="utf-8"))
        for op in ops.values():
            oid = op["id"]
            needed["avatars"].add(oid)
            needed["avatars"].add(f"{oid}_2")
            if oid == "char_002_amiya":
                needed["avatars"].add(f"{oid}_1")
            if op.get("branch", {}).get("id"):
                needed["subclass"].add(f"sub_{op['branch']['id']}_icon")
            for sk in op.get("skillData") or []:
                sid = sk.get("iconId") or sk.get("skillId")
                if sid:
                    needed["skills"].add(str(sid).replace("#", "_"))
            for mod in op.get("moduleData") or []:
                if mod.get("moduleId"):
                    needed["equip_img"].add(mod["moduleId"])
                if mod.get("typeName"):
                    needed["equip_type"].add(mod["typeName"].lower())

    if skins_path.is_file():
        skins = json.loads(skins_path.read_text(encoding="utf-8"))
        for list_skins in skins.values():
            for sk in list_skins:
                if sk.get("avatarId"):
                    needed["avatars"].add(sk["avatarId"])

    if items_path.is_file():
        items = json.loads(items_path.read_text(encoding="utf-8"))
        for it in items.values():
            if it.get("iconId"):
                needed["items"].add(it["iconId"])

    return needed


def select_target_bundles(ab_infos: list[dict]) -> list[tuple[str, str]]:
    selected: list[tuple[str, str]] = []
    for info in ab_infos:
        name = info.get("name", "")
        if name.startswith("spritepack/ui_char_avatar_") or name == "arts/charavatars/avatar_hub.ab":
            selected.append(("avatars", name))
        elif name.startswith("spritepack/skill_icons_") or name == "arts/skills/hub_skillicon.ab":
            selected.append(("skills", name))
        elif name.startswith("arts/ui_item_icons_") or name in (
            "arts/items/item_icons_no_tiny_hub.ab",
            "arts/items/item_icons_stack_hub.ab",
        ):
            selected.append(("items", name))
        elif name.startswith("spritepack/ui_equip_big_img_hub_"):
            selected.append(("equip_img", name))
        elif name.startswith("spritepack/ui_equip_type_direction_hub_"):
            selected.append(("equip_type", name))
        elif name.startswith("spritepack/ui_sub_profession_icon_hub_"):
            selected.append(("subclass", name))
        elif name == "arts/profession_hub.ab":
            selected.append(("classes", name))
        elif name == "arts/specialized_hub.ab":
            selected.append(("rank", name))
        elif name == "arts/number_hub.ab":
            selected.append(("rank_num", name))
        elif name == "ui/pages/uni_equip_page.ab":
            selected.append(("equip_stage", name))
        elif name == "arts/elite_hub.ab":
            selected.append(("elite", name))
        elif name == "arts/potential_hub.ab":
            selected.append(("potential", name))
    return selected


def safe_stem(name: str) -> str:
    return (
        name.replace("#", "_")
        .replace("+", "p")
        .replace("[", "_")
        .replace("]", "_")
        .replace(" ", "_")
        .replace("'", "_")
    )


def target_rel_path(category: str, sprite_name: str, needed: dict[str, set[str]] | None) -> str | None:
    if category == "avatars":
        if needed and sprite_name not in needed["avatars"]:
            return None
        return f"avatars/{safe_stem(sprite_name)}.webp"
    if category == "skills":
        clean = sprite_name[len("skill_icon_") :] if sprite_name.startswith("skill_icon_") else sprite_name
        if needed and clean not in needed["skills"]:
            return None
        return f"skills/{safe_stem(clean)}.webp"
    if category == "items":
        if needed and sprite_name not in needed["items"]:
            return None
        return f"items/{safe_stem(sprite_name)}.webp"
    if category == "equip_img":
        if needed and sprite_name not in needed["equip_img"]:
            return None
        return f"equip/{safe_stem(sprite_name)}.webp"
    if category == "equip_type":
        low = sprite_name.lower()
        if needed and low not in needed["equip_type"]:
            return None
        return f"equip/{safe_stem(low)}.webp"
    if category == "subclass":
        if needed and sprite_name not in needed["subclass"]:
            return None
        return f"subclass/{safe_stem(sprite_name)}.webp"
    if category == "classes":
        cls = CLASS_MAP.get(sprite_name)
        return f"classes/class_{cls}.webp" if cls else None
    if category == "rank":
        m = re.fullmatch(r"specialized_([123])", sprite_name)
        return f"rank/m-{m.group(1)}.webp" if m else None
    if category == "rank_num":
        m = re.fullmatch(r"solid_([1-7])", sprite_name)
        return f"rank/{m.group(1)}.webp" if m else None
    if category == "equip_stage":
        m = re.fullmatch(r"(?:img_)?(stg[123])", sprite_name)
        return f"equip/img_{m.group(1)}.webp" if m else None
    if category == "elite":
        m = re.fullmatch(r"elite_([012])", sprite_name)
        return f"elite/{m.group(1)}_s_box.webp" if m else None
    if category == "potential":
        m = re.fullmatch(r"potential_([0-5])", sprite_name)
        return f"potential/{int(m.group(1)) + 1}.webp" if m else None
    return None


def extract_bundle(raw_dat: bytes, category: str, out_dir: Path, needed: dict[str, set[str]] | None) -> int:
    count = 0
    if raw_dat[:2] == b"PK":
        with zipfile.ZipFile(io.BytesIO(raw_dat)) as zf:
            bundles = [zf.read(name) for name in zf.namelist()]
    else:
        bundles = [raw_dat]

    for bundle_bytes in bundles:
        env = UnityPy.load(bundle_bytes)
        for obj in env.objects:
            if obj.type.name != "Sprite":
                continue
            sprite = obj.read()
            name = getattr(sprite, "m_Name", None)
            if not name:
                continue
            rel = target_rel_path(category, name, needed)
            if not rel:
                continue
            dest = out_dir / rel
            if dest.is_file():
                continue
            dest.parent.mkdir(parents=True, exist_ok=True)
            img = sprite.image
            img.save(dest, format="WEBP", quality=90, method=4)
            count += 1
    return count


def main() -> None:
    parser = argparse.ArgumentParser(description="Extract ZOOT WebP sprites from official AssetBundles.")
    parser.add_argument("--out", default=".cache/game-assets/images", help="Output directory for extracted .webp images")
    parser.add_argument("--data-dir", default="data", help="Path to ZOOT compiled JSON directory")
    parser.add_argument("--region", choices=["en", "cn", "both"], default="both", help="Server CDNs to scan")
    parser.add_argument("--only-needed", action="store_true", help="Only extract assets referenced in data/*.json")
    parser.add_argument("--overwrite", action="store_true", help="Re-extract existing .webp files")
    parser.add_argument("--limit", type=int, default=0, help="Optional cap on bundles per region (for smoke tests)")
    args = parser.parse_args()

    out_dir = Path(args.out)
    out_dir.mkdir(parents=True, exist_ok=True)
    needed = build_needed_sets(Path(args.data_dir)) if args.only_needed else None

    if args.overwrite:
        for p in out_dir.rglob("*.webp"):
            p.unlink()

    regions = ["en", "cn"] if args.region == "both" else [args.region]
    total_saved = 0
    for region in regions:
        print(f"Fetching {region.upper()} official hot_update_list…")
        asset_base, ab_infos = get_asset_manifest(region)
        targets = select_target_bundles(ab_infos)
        if args.limit > 0:
            targets = targets[: args.limit]
        print(f"  {len(targets)} sprite bundles matched on {region.upper()}")
        for idx, (cat, ab_name) in enumerate(targets, 1):
            url = f"{asset_base}/{bundle_dat_name(ab_name)}"
            try:
                raw = fetch_bytes(url)
                saved = extract_bundle(raw, cat, out_dir, needed)
                total_saved += saved
                if saved > 0 or idx % 10 == 0 or idx == len(targets):
                    print(f"  [{idx}/{len(targets)}] {ab_name}: +{saved} webp")
            except Exception as exc:
                print(f"  warn: skipped {ab_name} ({exc})", file=sys.stderr)

    print(f"Done. Extracted {total_saved} new WebP assets into {out_dir}")


if __name__ == "__main__":
    main()
