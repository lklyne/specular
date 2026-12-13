import { eq } from "drizzle-orm";

import { getDb } from "./db";
import type { Env } from "./env";
import { versions } from "./schema";

/**
 * Live HTML pages: the HTML files a published canvas names and the files
 * beside them, served as a website on a host of their own (`SITES_ORIGIN`).
 * Their scripts run, so they must never share an origin, cookies or storage
 * with the viewer and the API, and that host answers nothing else.
 *
 *   GET <SITES_ORIGIN>/<versionId>/<path>
 *
 * `versionId` is the published version's random id, which only a link's
 * holder learns from its manifest; `path` is the file's path beside the
 * `.canvas`, as the manifest's `sites` names it.
 *
 * A `SITES_ORIGIN` with a path, such as `http://127.0.0.1:8787/sites`, is
 * for local development, where one `wrangler dev` port answers both: a
 * site is a request on that origin under that path, and the browser keeps
 * it apart from the viewer (`http://localhost:8787`) by the other hostname.
 * A `SITES_ORIGIN` on one of the viewer's own origins would hand its
 * scripts the viewer's cookies and storage, so it serves no sites at all.
 */

const VERSION = /^[0-9a-f]{64}$/;

/** The types a site's files are served as, by extension. */
const TYPES: Record<string, string> = {
  html: "text/html; charset=utf-8",
  htm: "text/html; charset=utf-8",
  css: "text/css; charset=utf-8",
  js: "text/javascript; charset=utf-8",
  mjs: "text/javascript; charset=utf-8",
  json: "application/json; charset=utf-8",
  map: "application/json; charset=utf-8",
  txt: "text/plain; charset=utf-8",
  md: "text/markdown; charset=utf-8",
  xml: "application/xml; charset=utf-8",
  svg: "image/svg+xml",
  png: "image/png",
  jpg: "image/jpeg",
  jpeg: "image/jpeg",
  gif: "image/gif",
  webp: "image/webp",
  avif: "image/avif",
  ico: "image/x-icon",
  woff: "font/woff",
  woff2: "font/woff2",
  ttf: "font/ttf",
  otf: "font/otf",
  wasm: "application/wasm",
  mp4: "video/mp4",
  webm: "video/webm",
  mp3: "audio/mpeg",
  wav: "audio/wav",
  pdf: "application/pdf",
};

/** Where sites are served: an origin, and a path on it only in development. */
interface SitesAddress {
  origin: string;
  /** `""`, or a path with no trailing slash. */
  path: string;
}

function sitesAddress(env: Env): SitesAddress | null {
  if (!env.SITES_ORIGIN) return null;
  let url: URL;
  try {
    url = new URL(env.SITES_ORIGIN);
  } catch {
    return null;
  }
  if (viewerOrigins(env).includes(url.origin)) {
    console.warn(`SITES_ORIGIN ${url.origin} is the viewer's origin: live HTML pages are off`);
    return null;
  }
  return { origin: url.origin, path: url.pathname.replace(/\/+$/, "") };
}

/** The origin the viewer frames sites from, or `null` when there are none. */
export function sitesOrigin(env: Env): string | null {
  return sitesAddress(env)?.origin ?? null;
}

/** The address a version's site paths are appended to, or `null`. */
export function sitesUrl(env: Env, versionId: string): string | null {
  const sites = sitesAddress(env);
  return sites ? `${sites.origin}${sites.path}/${versionId}/` : null;
}

/** Whether `url` is a request for a site. */
export function isSitesRequest(url: URL, env: Env): boolean {
  const sites = sitesAddress(env);
  if (!sites) return false;
  if (url.origin !== sites.origin) return false;
  return !sites.path || url.pathname.startsWith(`${sites.path}/`);
}

/** The origins the viewer is served from, the only ones that may frame a site. */
function viewerOrigins(env: Env): string[] {
  const listed = [env.BETTER_AUTH_URL, ...(env.OTHER_ORIGINS ?? "").split(",")];
  const origins = listed.flatMap((each) => {
    try {
      return [new URL(each.trim()).origin];
    } catch {
      return [];
    }
  });
  return [...new Set(origins)];
}

/** The file `path` in a version's manifest names, as a site path asks. */
function sitePath(segments: string[]): string | null {
  try {
    const path = segments.map(decodeURIComponent).join("/");
    return path === "" || path.endsWith("/") ? `${path}index.html` : path;
  } catch {
    return null;
  }
}

function typeOf(path: string): string {
  const extension = path.slice(path.lastIndexOf(".") + 1).toLowerCase();
  return TYPES[extension] ?? "application/octet-stream";
}

function notFound(): Response {
  return new Response("Not found", { status: 404 });
}

/**
 * Every request on the sites host. A site's page may run scripts and keep
 * storage, but only inside the viewer's frame: another site cannot frame it,
 * and a browser that says it is opening it as a top-level page is refused,
 * so a shared file is never a page of its own under this domain.
 */
export async function serveSite(request: Request, env: Env): Promise<Response> {
  if (request.method !== "GET" && request.method !== "HEAD") return notFound();
  if (request.headers.get("sec-fetch-dest") === "document") return notFound();

  const url = new URL(request.url);
  const prefix = sitesAddress(env)?.path ?? "";
  const [versionId, ...rest] = url.pathname.slice(prefix.length).split("/").slice(1);
  if (!versionId || !VERSION.test(versionId)) return notFound();
  const path = sitePath(rest);
  if (path === null) return notFound();

  const row = await getDb(env)
    .select({ manifest: versions.manifest })
    .from(versions)
    .where(eq(versions.versionId, versionId))
    .get();
  if (!row) return notFound();
  const sites = (JSON.parse(row.manifest) as { sites?: Record<string, string> }).sites;
  const hash = sites && Object.hasOwn(sites, path) ? sites[path] : undefined;
  if (!hash) return notFound();
  const object = await env.ASSETS.get(`assets/${hash}`);
  if (!object) return notFound();

  const headers = new Headers({
    "content-type": typeOf(path),
    "content-security-policy": [
      `frame-ancestors ${viewerOrigins(env).join(" ")}`,
      "sandbox allow-scripts allow-same-origin allow-forms",
    ].join("; "),
    "x-content-type-options": "nosniff",
    "referrer-policy": "no-referrer",
    // A version never changes, but a short life keeps a removed doc's
    // files from lingering in caches.
    "cache-control": "public, max-age=3600",
    etag: object.httpEtag,
  });
  return new Response(request.method === "HEAD" ? null : object.body, { headers });
}
