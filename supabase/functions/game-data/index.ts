const USER_AGENT = "Dalvik/2.1.0 (Linux; U; Android 11; KB2000 Build/RP1A.201005.001)";

const ENDPOINTS = {
  en: "https://ak-conf.arknights.global/config/prod/official/network_config",
  jp: "https://ak-conf.arknights.jp/config/prod/official/network_config",
  kr: "https://ak-conf.arknights.kr/config/prod/official/network_config",
  cn: "https://ak-conf.hypergryph.com/config/prod/official/network_config",
} as const;

const CORS_HEADERS = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Headers": "authorization, x-client-info, apikey, content-type",
  "Access-Control-Allow-Methods": "GET, OPTIONS",
};

function json(status: number, body: unknown, cacheControl = "public, max-age=300"): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: {
      ...CORS_HEADERS,
      "Content-Type": "application/json; charset=utf-8",
      "Cache-Control": cacheControl,
    },
  });
}

async function fetchLiveVersion(configUrl: string) {
  try {
    const res = await fetch(configUrl, {
      headers: { "User-Agent": USER_AGENT },
      signal: AbortSignal.timeout(10_000),
    });
    if (!res.ok) return null;
    const body = (await res.json()) as { content?: string };
    const content = typeof body.content === "string" ? JSON.parse(body.content) : null;
    const hv = content?.configs?.[content.funcVer]?.network?.hv;
    if (!hv) return null;
    const verRes = await fetch(String(hv).replace("{0}", "Android"), {
      headers: { "User-Agent": USER_AGENT },
      signal: AbortSignal.timeout(10_000),
    });
    if (!verRes.ok) return null;
    return (await verRes.json()) as { resVersion: string; clientVersion: string };
  } catch {
    return null;
  }
}

Deno.serve(async (req: Request) => {
  if (req.method === "OPTIONS") {
    return new Response("ok", { headers: CORS_HEADERS });
  }
  if (req.method !== "GET") {
    return json(405, { error: "Method not allowed." }, "no-store");
  }

  const url = new URL(req.url);
  const suffix = url.pathname.replace(/^.*\/game-data/, "") || "/manifest";
  const supabaseUrl = (Deno.env.get("SUPABASE_URL") ?? "").replace(/\/+$/, "");

  if (suffix === "/live-version") {
    const [en, jp, kr, cn] = await Promise.all([
      fetchLiveVersion(ENDPOINTS.en),
      fetchLiveVersion(ENDPOINTS.jp),
      fetchLiveVersion(ENDPOINTS.kr),
      fetchLiveVersion(ENDPOINTS.cn),
    ]);
    return json(200, { checkedAt: new Date().toISOString(), liveVersions: { en, jp, kr, cn } });
  }

  if (suffix === "/manifest" || suffix === "/") {
    const storageBase = supabaseUrl ? `${supabaseUrl}/storage/v1/object/public/game-data` : null;
    if (storageBase) {
      try {
        const upstream = await fetch(`${storageBase}/manifest.json`, {
          signal: AbortSignal.timeout(8_000),
        });
        if (upstream.ok) {
          const manifest = await upstream.json();
          return json(200, {
            ...manifest,
            dataBaseUrl: storageBase,
            assetsBaseUrl: `${supabaseUrl}/storage/v1/object/public/game-assets/images`,
          });
        }
      } catch {
        // Fall through to live version summary
      }
    }

    const [en, jp, kr, cn] = await Promise.all([
      fetchLiveVersion(ENDPOINTS.en),
      fetchLiveVersion(ENDPOINTS.jp),
      fetchLiveVersion(ENDPOINTS.kr),
      fetchLiveVersion(ENDPOINTS.cn),
    ]);
    return json(200, {
      schemaVersion: 1,
      updatedAt: new Date().toISOString(),
      dataBaseUrl: storageBase,
      liveVersions: { en, jp, kr, cn },
    });
  }

  return json(404, { error: "Not found." }, "no-store");
});
