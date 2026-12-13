// A page address's origin, as a browser computes it: scheme, lowercased
// host and port, with the scheme's default port dropped. Only the schemes
// whose origins are tuples get one; about:, file:, data:, blob: and a
// string that is not an address answer null and are listed apart.
const DEFAULT_PORT = { http: "80", https: "443", ws: "80", wss: "443", ftp: "21" };

export function originOf(url) {
  const text = String(url || "").trim();
  const scheme = /^([a-zA-Z][a-zA-Z0-9+.-]*):/.exec(text);
  if (scheme == null) return null;
  const name = scheme[1].toLowerCase();
  if (!(name in DEFAULT_PORT)) return null;
  const rest = text.slice(scheme[0].length).replace(/^[\/\\]+/, "");
  const authority = rest.split(/[\/\\?#]/, 1)[0].replace(/^.*@/, "");
  const ipv6 = /^(\[[^\]]*\])(?::(\d*))?$/.exec(authority);
  const plain = /^([^:\[\]]*)(?::(\d*))?$/.exec(authority);
  const match = ipv6 || plain;
  if (match == null || match[1] === "") return null;
  const host = match[1].toLowerCase().replace(/\.$/, "");
  const digits = match[2] || "";
  const port = digits === "" ? "" : String(Number(digits));
  if (port !== "" && (Number(port) > 65535)) return null;
  const shown = port === "" || port === DEFAULT_PORT[name] ? "" : `:${port}`;
  return `${name}://${host}${shown}`;
}

// Why an address has no origin, for its row.
export function noOriginReason(url) {
  const scheme = /^([a-zA-Z][a-zA-Z0-9+.-]*):/.exec(String(url || "").trim());
  return scheme == null ? "not an address" : `${scheme[1].toLowerCase()}:`;
}

// The active canvas's pages grouped by origin, in canvas order (front of
// the stack last, as `canvas/items` lists them); pages with no origin
// come last in a group of their own (`origin: null`).
export function groupPages(items) {
  const groups = new Map();
  const none = [];
  for (const item of items) {
    if (item.kind !== "page") continue;
    const origin = originOf(item.url);
    if (origin == null) {
      none.push(item);
      continue;
    }
    if (!groups.has(origin)) groups.set(origin, []);
    groups.get(origin).push(item);
  }
  const out = [...groups.entries()]
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([origin, pages]) => ({ origin, pages }));
  if (none.length > 0) out.push({ origin: null, pages: none });
  return out;
}
