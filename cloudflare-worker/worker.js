// Tmonitor anonymous Feedback & Bug Report relay for Cloudflare Workers.
// Secrets required (set in Cloudflare Dashboard -> Settings -> Variables & Secrets):
//   GITHUB_TOKEN  — fine-grained PAT with Issues: Read and Write on tsid001/Tmonitor only
// Optional variables:
//   GITHUB_REPO   — defaults to "tsid001/Tmonitor"

const DEFAULT_REPO = "tsid001/Tmonitor";
const MAX_PER_HOUR = 5;
const CORS_HEADERS = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Methods": "POST, OPTIONS",
  "Access-Control-Allow-Headers": "Content-Type",
};

function json(data, status = 200) {
  return new Response(JSON.stringify(data), {
    status,
    headers: { "Content-Type": "application/json", ...CORS_HEADERS },
  });
}

async function sha256Hex(text) {
  const buf = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
  return [...new Uint8Array(buf)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

async function checkRateLimit(request) {
  const ip = request.headers.get("CF-Connecting-IP") || "unknown";
  const bucket = Math.floor(Date.now() / 3_600_000);
  const keyHash = await sha256Hex(`${ip}:${bucket}`);
  const cacheKey = new Request(`https://rate.local/${keyHash}`);
  const cache = caches.default;

  const cached = await cache.match(cacheKey);
  const count = cached ? parseInt(await cached.text(), 10) || 0 : 0;
  if (count >= MAX_PER_HOUR) return false;

  await cache.put(
    cacheKey,
    new Response(String(count + 1), {
      headers: { "Cache-Control": "max-age=3600" },
    })
  );
  return true;
}

function clean(val, maxLen) {
  return typeof val === "string" ? val.trim().slice(0, maxLen) : "";
}

export default {
  async fetch(request, env) {
    if (request.method === "OPTIONS") {
      return new Response(null, { status: 204, headers: CORS_HEADERS });
    }
    if (request.method !== "POST") {
      return json({ ok: false, error: "Method not allowed" }, 405);
    }
    if (!env.GITHUB_TOKEN) {
      return json({ ok: false, error: "Relay not configured" }, 500);
    }

    const allowed = await checkRateLimit(request);
    if (!allowed) {
      return json({ ok: false, error: "Rate limit reached. Try again later." }, 429);
    }

    let payload;
    try {
      payload = await request.json();
    } catch {
      return json({ ok: false, error: "Invalid JSON" }, 400);
    }

    // Silent honeypot for automated bots
    if (payload.hp) {
      return json({ ok: true, issue: 0 });
    }

    const isBug = payload.type === "bug";
    const rawTitle = clean(payload.title, 120);
    const body = clean(payload.body, 3000);
    const sysinfo = clean(payload.sysinfo, 600);

    if (!rawTitle && !body) {
      return json({ ok: false, error: "Summary or details required" }, 400);
    }

    const prefix = isBug ? "[Bug]" : "[Feedback]";
    const title = rawTitle ? `${prefix} ${rawTitle}` : `${prefix} Anonymous report`;

    let md = isBug ? "### Bug Report\n" : "### Feedback\n";
    md += (body || rawTitle) + "\n";
    if (sysinfo) {
      md += `\n### Anonymous System Info\n\`\`\`text\n${sysinfo}\n\`\`\`\n`;
    }
    md += "\n_Submitted anonymously via Tmonitor in-app feedback._";

    const repo = env.GITHUB_REPO || DEFAULT_REPO;
    const ghRes = await fetch(`https://api.github.com/repos/${repo}/issues`, {
      method: "POST",
      headers: {
        Authorization: `Bearer ${env.GITHUB_TOKEN}`,
        Accept: "application/vnd.github+json",
        "User-Agent": "Tmonitor-Feedback-Relay",
        "Content-Type": "application/json",
      },
      body: JSON.stringify({
        title,
        body: md,
        labels: [isBug ? "bug" : "feedback"],
      }),
    });

    if (!ghRes.ok) {
      return json({ ok: false, error: `GitHub API error (${ghRes.status})` }, 502);
    }

    const created = await ghRes.json();
    return json({ ok: true, issue: created.number, url: created.html_url });
  },
};
