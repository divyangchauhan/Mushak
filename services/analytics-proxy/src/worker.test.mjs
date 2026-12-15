import assert from "node:assert/strict";
import { afterEach, test } from "node:test";
import worker from "./worker.js";

const originalFetch = globalThis.fetch;

afterEach(() => {
  globalThis.fetch = originalFetch;
});

test("GET /health returns 200 ok without hitting upstream", async () => {
  let called = false;
  globalThis.fetch = async () => {
    called = true;
    return new Response("unexpected", { status: 500 });
  };

  const res = await worker.fetch(new Request("https://t.divyang.dev/health"), {}, {});
  assert.equal(res.status, 200);
  assert.deepEqual(await res.json(), { ok: true });
  assert.equal(called, false);
});

test("POST /i/v0/e/ forwards to eu.i.posthog.com and strips cookies and IP headers by default", async () => {
  let seenRequest;
  globalThis.fetch = async (req) => {
    seenRequest = req;
    return new Response(JSON.stringify({ status: "Ok" }), {
      status: 200,
      headers: {
        "content-type": "application/json",
        "set-cookie": "session=abc",
      },
    });
  };

  const req = new Request("https://t.divyang.dev/i/v0/e/", {
    method: "POST",
    headers: {
      "content-type": "application/json",
      cookie: "secret=1",
      "cf-connecting-ip": "203.0.113.10",
      "x-forwarded-for": "203.0.113.10",
      "x-real-ip": "203.0.113.10",
    },
    body: JSON.stringify({ event: "app_active" }),
  });

  const res = await worker.fetch(
    req,
    {
      POSTHOG_API_HOST: "eu.i.posthog.com",
      POSTHOG_ASSET_HOST: "eu-assets.i.posthog.com",
      STRIP_CLIENT_IP: "true",
    },
    {}
  );

  assert.equal(res.status, 200);
  assert.equal(res.headers.get("set-cookie"), null);
  assert.equal(seenRequest.url, "https://eu.i.posthog.com/i/v0/e/");
  assert.equal(seenRequest.headers.get("cookie"), null);
  assert.equal(seenRequest.headers.get("cf-connecting-ip"), null);
  assert.equal(seenRequest.headers.get("x-forwarded-for"), null);
  assert.equal(seenRequest.headers.get("x-real-ip"), null);
});

test("GET /static/* routes to eu-assets.i.posthog.com", async () => {
  let seenUrl;
  globalThis.fetch = async (req) => {
    seenUrl = req.url;
    return new Response("console.log('ok')", { status: 200 });
  };
  const originalCaches = globalThis.caches;
  globalThis.caches = {
    default: {
      match: async () => undefined,
      put: async () => {},
    },
  };

  try {
    const res = await worker.fetch(
      new Request("https://t.divyang.dev/static/array.js?v=1"),
      {
        POSTHOG_API_HOST: "eu.i.posthog.com",
        POSTHOG_ASSET_HOST: "eu-assets.i.posthog.com",
      },
      { waitUntil: () => {} }
    );
    assert.equal(res.status, 200);
    assert.equal(seenUrl, "https://eu-assets.i.posthog.com/static/array.js?v=1");
  } finally {
    globalThis.caches = originalCaches;
  }
});

test("STRIP_CLIENT_IP=false forwards CF-Connecting-IP as X-Forwarded-For", async () => {
  let seenRequest;
  globalThis.fetch = async (req) => {
    seenRequest = req;
    return new Response("{}", { status: 200 });
  };

  await worker.fetch(
    new Request("https://t.divyang.dev/e/", {
      method: "POST",
      headers: { "cf-connecting-ip": "198.51.100.7" },
      body: "{}",
    }),
    { STRIP_CLIENT_IP: "false" },
    {}
  );

  assert.equal(seenRequest.headers.get("x-forwarded-for"), "198.51.100.7");
});
