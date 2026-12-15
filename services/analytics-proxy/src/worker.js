// Reusable PostHog EU reverse proxy for Cloudflare Workers.
// Works for desktop apps (Mushak, Shruti via /i/v0/e/) and web apps (ClinchCV
// via posthog-js /static/*, /array/*, /e/, /flags/, /decide/).

const DEFAULT_API_HOST = "eu.i.posthog.com";
const DEFAULT_ASSET_HOST = "eu-assets.i.posthog.com";

export default {
  async fetch(request, env, ctx) {
    const url = new URL(request.url);
    const { pathname, search } = url;

    if (pathname === "/health") {
      return new Response(JSON.stringify({ ok: true }), {
        status: 200,
        headers: { "content-type": "application/json" },
      });
    }

    const apiHost = env.POSTHOG_API_HOST || DEFAULT_API_HOST;
    const assetHost = env.POSTHOG_ASSET_HOST || DEFAULT_ASSET_HOST;
    const isAsset =
      pathname.startsWith("/static/") || pathname.startsWith("/array/");
    const targetHost = isAsset ? assetHost : apiHost;

    // Cache static JS assets at the Cloudflare edge for fast web loads.
    if (isAsset && request.method === "GET") {
      const cached = await caches.default.match(request);
      if (cached) {
        return cached;
      }
    }

    const headers = new Headers(request.headers);
    headers.set("host", targetHost);
    headers.delete("cookie");

    const stripIp = (env.STRIP_CLIENT_IP || "true").toLowerCase() !== "false";
    if (stripIp) {
      headers.delete("cf-connecting-ip");
      headers.delete("x-forwarded-for");
      headers.delete("true-client-ip");
      headers.delete("x-real-ip");
    } else {
      const clientIp = request.headers.get("cf-connecting-ip");
      if (clientIp) {
        headers.set("x-forwarded-for", clientIp);
      }
    }

    const hasBody = request.method !== "GET" && request.method !== "HEAD";
    const upstream = new Request(`https://${targetHost}${pathname}${search}`, {
      method: request.method,
      headers,
      body: hasBody ? request.body : undefined,
      ...(hasBody ? { duplex: "half" } : {}),
      redirect: "follow",
    });

    const response = await fetch(upstream);
    const outHeaders = new Headers(response.headers);
    outHeaders.delete("set-cookie");

    const proxied = new Response(response.body, {
      status: response.status,
      statusText: response.statusText,
      headers: outHeaders,
    });

    if (isAsset && request.method === "GET" && response.ok) {
      ctx.waitUntil(caches.default.put(request, proxied.clone()));
    }

    return proxied;
  },
};
