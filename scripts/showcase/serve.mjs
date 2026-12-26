import { picture } from "./recorder.mjs";
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { extname, join, normalize } from "node:path";

const types = { ".html": "text/html", ".js": "text/javascript", ".mjs": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".png": "image/png", ".jpg": "image/jpeg", ".json": "application/json", ".otf": "font/otf", ".woff2": "font/woff2" };

/** Serves `folder`, and other folders under a prefix ({ "/takes": dir }), on this computer only. */
export async function serve(folder, others = {}) {
  const server = createServer(async (req, res) => {
    if (req.url.startsWith("/picture?")) {
      const a = await picture(decodeURIComponent(req.url.slice(9)));
      return void res.writeHead(a.status, { "content-type": a.type }).end(a.body);
    }
    const path = normalize(decodeURIComponent(new URL(req.url, "http://x").pathname)).replace(/^([/\\.])+/, "");
    const other = Object.keys(others).find((p) => `/${path}`.startsWith(`${p}/`));
    const file = other ? join(others[other], path.slice(other.length)) : join(folder, path || "index.html");
    try {
      const body = await readFile(file);
      res.writeHead(200, { "content-type": types[extname(file)] ?? "application/octet-stream", "cache-control": "no-store" }).end(body);
    } catch {
      res.writeHead(404).end();
    }
  });
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  return { url: `http://127.0.0.1:${server.address().port}`, close: () => server.close() };
}
