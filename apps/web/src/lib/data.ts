import type { FactionData, GameData, Item, OperatorData, Skin } from "./types";

const BUNDLED_DATA_BASE = `${import.meta.env.BASE_URL}data`;
const REMOTE_DATA_BASE = (import.meta.env.VITE_DATA_BASE_URL as string | undefined)?.replace(/\/+$/, "");

let cache: Promise<GameData> | null = null;

async function fetchJson<T>(name: string): Promise<T> {
  if (REMOTE_DATA_BASE) {
    try {
      const remoteRes = await fetch(`${REMOTE_DATA_BASE}/${name}.json`, { cache: "no-cache" });
      if (remoteRes.ok) {
        return (await remoteRes.json()) as T;
      }
    } catch {
      // Fall back cleanly to bundled local /data assets.
    }
  }
  const response = await fetch(`${BUNDLED_DATA_BASE}/${name}.json`, { cache: "force-cache" });
  if (!response.ok) {
    throw new Error(`Could not load data/${name}.json (HTTP ${response.status})`);
  }
  return (await response.json()) as T;
}

/**
 * Loads the four game-data files once per session and keeps them in memory.
 * Prefers `VITE_DATA_BASE_URL` (e.g. Supabase Storage) when configured and
 * falls back cleanly to the bundled `/data` files.
 */
export function loadGameData(): Promise<GameData> {
  cache ??= (async () => {
    const [operators, items, skins, factions] = await Promise.all([
      fetchJson<Record<string, OperatorData>>("operators"),
      fetchJson<Record<string, Item>>("items"),
      fetchJson<Record<string, Skin[]>>("skins"),
      fetchJson<Record<string, FactionData>>("factions"),
    ]);

    const operatorList = Object.values(operators);
    const itemList = Object.values(items);

    return {
      operators: operatorList,
      operatorMap: operators,
      items: itemList,
      itemMap: items,
      skins,
      factions,
    };
  })();

  return cache;
}

export function getOperator(data: GameData, opId: string): OperatorData | undefined {
  return data.operatorMap[opId];
}

export function getItem(data: GameData, itemId: string): Item | undefined {
  return data.itemMap[itemId];
}
