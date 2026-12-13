import { afterEach, beforeEach, describe, expect, it } from "vitest";

import { bootServerHarness, SITES_ORIGIN, type ServerHarness } from "./harness";
import {
  connect,
  createLink,
  manifest,
  ownedEditDoc,
  uploadText,
} from "./helpers";

const PAGE = "<!doctype html><link rel=stylesheet href=style.css><script src=app.js></script>";

/** A doc published with a site in `demo/`; its sites URL, from the manifest. */
async function publishedSite(
  url: string,
): Promise<{ sitesUrl: string; versionId: string; docId: string }> {
  const { principal, docId, editToken } = await ownedEditDoc(url);
  const canvas = await uploadText(url, docId, editToken, "{\"nodes\":[],\"edges\":[]}");
  const sites = {
    "demo/index.html": await uploadText(url, docId, editToken, PAGE),
    "demo/style.css": await uploadText(url, docId, editToken, "body{color:red}"),
    "demo/app.js": await uploadText(url, docId, editToken, "localStorage.x=1"),
    "demo/my page.html": await uploadText(url, docId, editToken, "<p>spaced"),
  };
  const published = await fetch(`${url}/docs/${docId}/versions`, {
    method: "POST",
    headers: { authorization: `Bearer ${editToken}`, "content-type": "application/json" },
    body: JSON.stringify(manifest(canvas, { sites })),
  });
  expect(published.status).toBe(201);
  const view = await connect(url, await createLink(url, principal.cookie, docId, "view"));
  const res = await fetch(`${url}/docs/${docId}/manifest`, {
    headers: { authorization: `Bearer ${view}` },
  });
  const body = (await res.json()) as { sitesUrl: string; versionId: string };
  return { ...body, docId };
}

describe("live HTML pages on the sites host", () => {
  let harness: ServerHarness;

  beforeEach(async () => {
    harness = await bootServerHarness();
  });

  afterEach(async () => {
    await harness.dispose();
  });

  const site = (path: string, headers: Record<string, string> = {}) =>
    harness.mf.dispatchFetch(`${SITES_ORIGIN}/${path}`, { headers });

  it("serves a version's site files with their types, framed only by the viewer", async () => {
    const { sitesUrl, versionId } = await publishedSite(harness.url);
    expect(sitesUrl).toBe(`${SITES_ORIGIN}/${versionId}/`);

    const page = await harness.mf.dispatchFetch(`${sitesUrl}demo/index.html`, {
      headers: { "sec-fetch-dest": "iframe" },
    });
    expect(page.status).toBe(200);
    expect(await page.text()).toBe(PAGE);
    expect(page.headers.get("content-type")).toBe("text/html; charset=utf-8");
    const policy = page.headers.get("content-security-policy") ?? "";
    expect(policy).toContain("frame-ancestors http://localhost");
    expect(policy).toContain("sandbox allow-scripts allow-same-origin allow-forms");
    expect(page.headers.get("x-content-type-options")).toBe("nosniff");

    const types = await Promise.all(
      ["demo/style.css", "demo/app.js", "demo/", "demo/my%20page.html"].map(async (path) => {
        const res = await site(`${versionId}/${path}`);
        return [res.status, res.headers.get("content-type")];
      }),
    );
    expect(types).toEqual([
      [200, "text/css; charset=utf-8"],
      [200, "text/javascript; charset=utf-8"],
      [200, "text/html; charset=utf-8"],
      [200, "text/html; charset=utf-8"],
    ]);
  });

  it("answers nothing on the sites host but a published site file", async () => {
    const { versionId, docId } = await publishedSite(harness.url);
    const misses = [
      `${versionId}/demo/missing.css`,
      `${"0".repeat(64)}/demo/index.html`,
      `${versionId}/../${versionId}/x`,
      "api/auth/get-session",
      `docs/${docId}/manifest`,
      `c/${docId}`,
      "",
    ];
    for (const path of misses) {
      expect((await site(path)).status, path).toBe(404);
    }
    const signIn = await harness.mf.dispatchFetch(`${SITES_ORIGIN}/api/auth/sign-in/anonymous`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: "{}",
    });
    expect(signIn.status).toBe(404);
    // Opened as a page of its own rather than in the viewer's frame.
    const top = await site(`${versionId}/demo/index.html`, { "sec-fetch-dest": "document" });
    expect(top.status).toBe(404);
  });

  it("keeps the share host's session cookie off the sites host", async () => {
    const res = await fetch(`${harness.url}/api/auth/sign-in/anonymous`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: "{}",
    });
    const cookies = res.headers.getSetCookie();
    expect(cookies.length).toBeGreaterThan(0);
    for (const cookie of cookies) expect(cookie.toLowerCase()).not.toContain("domain=");
  });

  it("refuses a manifest whose site names an asset never uploaded", async () => {
    const { docId, editToken } = await ownedEditDoc(harness.url);
    const canvas = await uploadText(harness.url, docId, editToken, "{}");
    const missing = "0".repeat(64);
    const res = await fetch(`${harness.url}/docs/${docId}/versions`, {
      method: "POST",
      headers: { authorization: `Bearer ${editToken}`, "content-type": "application/json" },
      body: JSON.stringify(manifest(canvas, { sites: { "a/index.html": missing } })),
    });
    expect(res.status).toBe(400);
    expect(((await res.json()) as { asset: string }).asset).toBe(missing);
  });
});

describe("live HTML pages in local development", () => {
  it("are served under the sites origin's path on its host alone", async () => {
    const sitesOrigin = "http://127.0.0.1:8787/sites";
    const harness = await bootServerHarness({ sitesOrigin });
    try {
      const { sitesUrl, versionId, docId } = await publishedSite(harness.url);
      expect(sitesUrl).toBe(`${sitesOrigin}/${versionId}/`);
      const page = await harness.mf.dispatchFetch(`${sitesUrl}demo/index.html`);
      expect(page.status).toBe(200);
      expect(await page.text()).toBe(PAGE);
      expect((await harness.mf.dispatchFetch(`${sitesUrl}demo/gone.css`)).status).toBe(404);
      expect((await harness.mf.dispatchFetch(`http://127.0.0.1:8787/docs/${docId}/manifest`)).status).toBe(401);
      // The same path on the viewer's host is no site: its scripts would
      // share the viewer's origin.
      const onViewer = await harness.mf.dispatchFetch(
        `http://localhost/sites/${versionId}/demo/index.html`,
      );
      expect(onViewer.status).toBe(404);
      expect(await onViewer.text()).not.toBe(PAGE);
    } finally {
      await harness.dispose();
    }
  });

  it("are not served at all when the sites origin is the viewer's", async () => {
    // BETTER_AUTH_URL is http://localhost in the harness.
    const harness = await bootServerHarness({ sitesOrigin: "http://localhost/sites" });
    try {
      const { sitesUrl, versionId } = await publishedSite(harness.url);
      expect(sitesUrl).toBeNull();
      const page = await harness.mf.dispatchFetch(
        `http://localhost/sites/${versionId}/demo/index.html`,
      );
      expect(page.status).toBe(404);
    } finally {
      await harness.dispose();
    }
  });
});
