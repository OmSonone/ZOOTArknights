import crypto from "node:crypto";

const SALT = "886c085e4a8d30a703367b120dd8353948405ec2";
const U8_KEY = "91240f70c09a08a6bc72af1a5c8d4670";
const CHANNEL_ID = "3";
const TIMEOUT_MS = 25_000;

const SERVERS = {
  en: {
    pid: "US-ARKNIGHTS",
    lang: "en",
    sdk: "https://en-sdk-api.yostarplat.com",
    config: "https://ak-conf.arknights.global/config/prod/official/network_config",
  },
  jp: {
    pid: "JP-AK",
    lang: "jp",
    sdk: "https://jp-sdk-api.yostarplat.com",
    config: "https://ak-conf.arknights.jp/config/prod/official/network_config",
  },
  kr: {
    pid: "KR-ARKNIGHTS",
    lang: "ko",
    sdk: "https://jp-sdk-api.yostarplat.com",
    config: "https://ak-conf.arknights.kr/config/prod/official/network_config",
  },
} as const;

type ServerKey = keyof typeof SERVERS;

const BASE_HEADERS: Record<string, string> = {
  "Content-Type": "application/json",
  "X-Unity-Version": "2017.4.39f1",
  "User-Agent": "Dalvik/2.1.0 (Linux; U; Android 11; KB2000 Build/RP1A.201005.001)",
  Connection: "Keep-Alive",
};

const SUPPORTED_HOSTS = [
  "arknights.global",
  "arknights.jp",
  "arknights.kr",
  "yo-star.com",
  "yostarplat.com",
  "yostar.net",
  "yostar.co.jp",
  "yostar.kr",
  "hypergryph.com",
  "hg-cdn.com",
];

const CORS_HEADERS = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Headers": "authorization, x-client-info, apikey, content-type",
  "Access-Control-Allow-Methods": "GET, POST, OPTIONS",
};

function json(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: {
      ...CORS_HEADERS,
      "Content-Type": "application/json; charset=utf-8",
      "Cache-Control": "no-store",
    },
  });
}

class PublicImportError extends Error {
  readonly publicMessage: string;

  constructor(publicMessage: string) {
    super(publicMessage);
    this.publicMessage = publicMessage;
  }
}

function assertTrustedUrl(rawUrl: unknown, label: string): string {
  let parsed: URL;
  try {
    parsed = new URL(String(rawUrl));
  } catch {
    throw new PublicImportError(`Invalid ${label} URL in game network configuration.`);
  }
  if (parsed.protocol !== "https:") {
    throw new PublicImportError(`Untrusted ${label} URL protocol in game network configuration.`);
  }
  const host = parsed.hostname.toLowerCase();
  const allowed = SUPPORTED_HOSTS.some((domain) => host === domain || host.endsWith(`.${domain}`));
  if (!allowed) {
    throw new PublicImportError(`Untrusted ${label} host (${host}) in game network configuration.`);
  }
  return parsed.toString();
}

async function requestJson(
  url: string,
  opts: { method?: string; body?: string; headers?: Record<string, string> } = {},
) {
  let response: Response;
  try {
    response = await fetch(url, {
      method: opts.method ?? "GET",
      headers: opts.headers,
      body: opts.body,
      signal: AbortSignal.timeout(TIMEOUT_MS),
    });
  } catch (error) {
    throw new PublicImportError(
      error instanceof Error && error.name === "TimeoutError"
        ? "The game server did not respond in time."
        : `Network error while contacting ${new URL(url).host}.`,
    );
  }
  const text = await response.text();
  let data: Record<string, unknown> | null = null;
  try {
    data = text ? (JSON.parse(text) as Record<string, unknown>) : null;
  } catch {
    data = null;
  }
  return { ok: response.ok, status: response.status, data };
}

function sdkHeaders(bodyString: string, server: ServerKey): Record<string, string> {
  const config = SERVERS[server];
  const head = {
    PID: config.pid,
    Channel: "googleplay",
    Platform: "android",
    Version: "4.10.0",
    GVersionNo: "2000112",
    GBuildNo: "",
    Lang: config.lang,
    DeviceID: crypto.randomUUID(),
    DeviceModel: "F9",
    UID: "",
    Token: "",
    Time: Math.floor(Date.now() / 1000),
  };
  const serialized = JSON.stringify(head);
  const sign = crypto
    .createHash("md5")
    .update(serialized + bodyString + SALT)
    .digest("hex")
    .toUpperCase();
  return {
    ...BASE_HEADERS,
    Authorization: JSON.stringify({ Head: head, Sign: sign }),
  };
}

function u8Sign(payload: Record<string, string | number>): string {
  const sorted = Object.keys(payload)
    .sort()
    .reduce<Record<string, string>>((acc, key) => {
      acc[key] = String(payload[key]);
      return acc;
    }, {});
  const query = new URLSearchParams(sorted).toString();
  return crypto.createHmac("sha1", U8_KEY).update(query).digest("hex").toLowerCase();
}

async function getNetworkConfig(server: ServerKey): Promise<Record<string, unknown>> {
  const { ok, data } = await requestJson(SERVERS[server].config, { headers: BASE_HEADERS });
  if (!ok || typeof data?.content !== "string") {
    throw new PublicImportError("Could not read the game network configuration.");
  }
  const content = JSON.parse(data.content) as {
    funcVer?: string;
    configs?: Record<string, { network?: Record<string, unknown> }>;
  };
  const network = content?.configs?.[content.funcVer ?? ""]?.network;
  if (!network) throw new PublicImportError("The game network configuration has an unexpected shape.");
  return network;
}

async function getVersionConfig(network: Record<string, unknown>) {
  if (!network.hv) throw new PublicImportError("The game network configuration is missing the version endpoint.");
  const url = assertTrustedUrl(String(network.hv).replace("{0}", "Android"), "version");
  const { ok, data } = await requestJson(url, { headers: BASE_HEADERS });
  if (!ok || !data?.clientVersion) throw new PublicImportError("Could not read the game client version.");
  return { resVersion: String(data.resVersion), clientVersion: String(data.clientVersion) };
}

async function requestU8Token(params: {
  uid: string;
  token: string;
  deviceId1: string;
  deviceId2: string;
  deviceId3: string;
  network: Record<string, unknown>;
}) {
  if (!params.network.u8) throw new PublicImportError("The game network configuration is missing the u8 endpoint.");
  const u8Base = assertTrustedUrl(params.network.u8, "u8").replace(/\/+$/, "");
  const body: Record<string, string | number> = {
    appId: "1",
    platform: 1,
    channelId: CHANNEL_ID,
    subChannel: CHANNEL_ID,
    extension: JSON.stringify({ type: 1, uid: params.uid, token: params.token }),
    worldId: CHANNEL_ID,
    deviceId: params.deviceId1,
    deviceId2: params.deviceId2,
    deviceId3: params.deviceId3,
  };
  body.sign = u8Sign(body);

  const { ok, data } = await requestJson(`${u8Base}/user/v1/getToken`, {
    method: "POST",
    body: JSON.stringify(body),
    headers: BASE_HEADERS,
  });
  if (!ok || data?.result !== 0 || !data?.token) {
    throw new PublicImportError("The game server rejected the account token.");
  }
  return { uid: String(data.uid), token: String(data.token) };
}

async function requestLoginSecret(params: {
  u8: { uid: string; token: string };
  deviceId1: string;
  deviceId2: string;
  deviceId3: string;
  network: Record<string, unknown>;
}) {
  if (!params.network.gs) throw new PublicImportError("The game network configuration is missing the gs endpoint.");
  const gsBase = assertTrustedUrl(params.network.gs, "gs").replace(/\/+$/, "");
  const version = await getVersionConfig(params.network);
  const body = {
    platform: 1,
    networkVersion: "1",
    assetsVersion: version.resVersion,
    clientVersion: version.clientVersion,
    token: params.u8.token,
    uid: params.u8.uid,
    deviceId: params.deviceId1,
    deviceId2: params.deviceId2,
    deviceId3: params.deviceId3,
  };
  const { ok, data } = await requestJson(`${gsBase}/account/login`, {
    method: "POST",
    body: JSON.stringify(body),
    headers: { ...BASE_HEADERS, secret: "", seqnum: "1", uid: params.u8.uid },
  });
  if (!ok || data?.result !== 0 || !data?.secret) {
    throw new PublicImportError("The game server rejected the login.");
  }
  return { uid: String(data.uid ?? params.u8.uid), secret: String(data.secret) };
}

async function requestSyncData(secret: string, uid: string, network: Record<string, unknown>) {
  const gsBase = assertTrustedUrl(network.gs, "gs").replace(/\/+$/, "");
  const { ok, data } = await requestJson(`${gsBase}/account/syncData`, {
    method: "POST",
    body: JSON.stringify({ platform: 1 }),
    headers: { ...BASE_HEADERS, secret, uid, seqnum: "2" },
  });
  if (!ok || data?.result !== 0 || !data?.user) {
    throw new PublicImportError("The game server did not return account data.");
  }
  return data.user;
}

async function fetchWithSession(
  token: { result: number; uid: string; token: string },
  deviceId: string,
  server: ServerKey,
) {
  const network = await getNetworkConfig(server);
  const deviceId2 = "86" + crypto.randomInt(1000000000000, 9999999999999);
  const deviceId3 = crypto.randomUUID();
  const u8 = await requestU8Token({
    uid: token.uid,
    token: token.token,
    deviceId1: deviceId,
    deviceId2,
    deviceId3,
    network,
  });
  const secret = await requestLoginSecret({ u8, deviceId1: deviceId, deviceId2, deviceId3, network });
  const user = await requestSyncData(secret.secret, secret.uid, network);
  return { user, tokenData: { deviceId, token } };
}

Deno.serve(async (req: Request) => {
  if (req.method === "OPTIONS") {
    return new Response("ok", { headers: CORS_HEADERS });
  }

  const url = new URL(req.url);
  const suffix = url.pathname.replace(/^.*\/yostar-import/, "") || "/";

  try {
    if (req.method === "GET" && (suffix === "/health" || suffix === "/")) {
      return json(200, { ok: true, servers: Object.keys(SERVERS), runtime: "supabase-edge" });
    }

    if (req.method !== "POST") {
      return json(405, { error: "Method not allowed." });
    }

    let body: Record<string, unknown>;
    try {
      const parsed = (await req.json()) as unknown;
      if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
        return json(400, { error: "Invalid JSON request body." });
      }
      body = parsed as Record<string, unknown>;
    } catch {
      console.error("yostar-import: malformed JSON request body");
      return json(400, { error: "Invalid JSON request body." });
    }
    const server = String(body?.server ?? "") as ServerKey;
    if (!(server in SERVERS)) {
      return json(400, { error: `Unsupported server "${server}".` });
    }

    if (suffix === "/mail") {
      const email = String(body?.email ?? "").trim();
      if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email)) {
        return json(400, { error: "Enter a valid email address." });
      }
      const reqBody = JSON.stringify({ Account: email, Randstr: "", Ticket: "" });
      const { ok, data } = await requestJson(`${SERVERS[server].sdk}/yostar/send-code`, {
        method: "POST",
        body: reqBody,
        headers: sdkHeaders(reqBody, server),
      });
      if (!ok || (typeof data?.Code === "number" && data.Code !== 200)) {
        return json(502, { error: String(data?.Msg || data?.message || "Yostar refused to send the code.") });
      }
      return json(200, { ok: true });
    }

    if (suffix === "/data") {
      if (body?.tokenData && typeof body.tokenData === "object") {
        const td = body.tokenData as { deviceId?: string; token?: { uid?: string; token?: string; result?: number } };
        if (!td.token?.uid || !td.token?.token) {
          return json(400, { error: "Invalid saved token payload." });
        }
        const deviceId = td.deviceId || crypto.randomUUID();
        const result = await fetchWithSession(
          { result: 0, uid: String(td.token.uid), token: String(td.token.token) },
          deviceId,
          server,
        );
        return json(200, result);
      }

      const email = String(body?.email ?? "").trim();
      const code = String(body?.code ?? "").trim();
      if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email) || code.length < 4 || code.length > 8) {
        return json(400, { error: "Enter a valid email address and verification code." });
      }

      const authBody = JSON.stringify({ Account: email, Code: code });
      const auth = await requestJson(`${SERVERS[server].sdk}/yostar/get-auth`, {
        method: "POST",
        body: authBody,
        headers: sdkHeaders(authBody, server),
      });
      const authData = auth.data?.Data as { Token?: string } | undefined;
      if (!auth.ok || auth.data?.Code !== 200 || !authData?.Token) {
        return json(401, { error: String(auth.data?.Msg || "That code was not accepted. Request a new one.") });
      }

      const loginBody = JSON.stringify({
        CheckAccount: 0,
        Geetest: {
          CaptchaID: null,
          CaptchaOutput: null,
          GenTime: null,
          LotNumber: null,
          PassToken: null,
        },
        OpenID: email,
        Secret: "",
        Token: authData.Token,
        Type: "yostar",
        UserName: email,
      });
      const login = await requestJson(`${SERVERS[server].sdk}/user/login`, {
        method: "POST",
        body: loginBody,
        headers: sdkHeaders(loginBody, server),
      });
      const userInfo = (login.data?.Data as { UserInfo?: { ID?: string; Token?: string } } | undefined)?.UserInfo;
      if (!login.ok || login.data?.Code !== 200 || !userInfo?.ID || !userInfo?.Token) {
        return json(401, { error: String(login.data?.Msg || "Yostar login failed.") });
      }

      const deviceId = crypto.randomUUID();
      const result = await fetchWithSession(
        { result: 0, uid: String(userInfo.ID), token: String(userInfo.Token) },
        deviceId,
        server,
      );
      return json(200, result);
    }

    return json(404, { error: "Unknown import route." });
  } catch (err) {
    if (err instanceof PublicImportError) {
      return json(502, { error: err.publicMessage });
    }
    console.error("yostar-import unexpected error:", err instanceof Error ? err.name : typeof err);
    return json(502, { error: "Game server import failed." });
  }
});
