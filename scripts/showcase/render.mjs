// Draws the showcase film from its recordings (docs/showcase.md).
//
//   node scripts/showcase/render.mjs stills          a review still of each scene, and one sheet
//   node scripts/showcase/render.mjs still 12.5 …    stills at these seconds
//   node scripts/showcase/render.mjs draft           the whole film, small and rough, to judge its pace
//   node scripts/showcase/render.mjs draft 19-24 …   the same, drawing only these seconds again
//   node scripts/showcase/render.mjs film            the master, the README version and the poster
import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync } from "node:fs";
import { mkdir, readdir, readFile, rename, rm, stat, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { ffmpeg, root, takesDir, work } from "./paths.mjs";
import { openPage } from "./recorder.mjs";
import { serve } from "./serve.mjs";
import { writeSound } from "./sound.mjs";
import { LENGTH } from "./film/score.js";

const FPS = 60;
const site = await serve(fileURLToPath(new URL("film", import.meta.url)), { "/takes": takesDir, "/three": join(root, "node_modules", "three", "build"), "/brand": join(root, "docs", "brand") });

async function openFilm(size = 1) {
  const page = await openPage({ url: `${site.url}/?quality=${process.env.QUALITY ?? (size < 1 ? 1 : 4)}&size=${size}`, width: 1920, height: 1080, scale: 1, clock: false });
  await page.evaluate("new Promise((r) => { const wait = () => (window.filmReady ? window.filmReady.then(r) : setTimeout(wait, 20)); wait(); })");
  return page;
}
const shot = async (page, t, options) => {
  await page.evaluate(`seek(${t})`);
  return Buffer.from((await page.cdp("Page.captureScreenshot", options)).data, "base64");
};
const run = (args) => { const r = spawnSync(ffmpeg, ["-v", "error", "-y", ...args], { stdio: ["ignore", "inherit", "inherit"] }); if (r.status) throw new Error(`ffmpeg ${args.join(" ")}`); };

const [what = "stills", ...rest] = process.argv.slice(2);
if (what === "still" || what === "stills") {
  const times = rest.length ? rest.map(Number) : [1, 2.8, 4.4, 6, 9.4, 11.4, 12.7, 14, 16.2, 17.6, 20.4, 21.4, 23.6, 25.5, 27.4, 30.6, 32, 33.4, 35.7, 36.8, 37.6, 40];
  const dir = join(work, "stills");
  await mkdir(dir, { recursive: true });
  const page = await openFilm(Number(process.env.SIZE ?? 1));
  const files = [];
  for (const t of times) {
    const file = join(dir, `${t.toFixed(2).padStart(5, "0")}.png`);
    await writeFile(file, await shot(page, t, { format: "png" }));
    files.push(file);
  }
  if (page.errors.length) console.error(page.errors.join("\n"));
  await page.close();
  console.log(files.join("\n"));
} else if (what === "draft") {
  const fps = 30, total = LENGTH * fps, out = join(work, "out"), dir = join(work, "draft-frames");
  const again = rest.map((x) => x.split("-").map((v) => v * fps));
  if (!again.length) await rm(dir, { recursive: true, force: true });
  const todo = Array.from({ length: total }, (_, n) => n).filter((n) => !again.length || again.some(([a, b]) => n >= a && n < b));
  await mkdir(dir, { recursive: true }); await mkdir(out, { recursive: true });
  await Promise.all([0, 1, 2].map(async () => {
    const page = await openFilm(1 / 3);
    for (let n; (n = todo.shift()) !== undefined; ) await writeFile(join(dir, `${String(n).padStart(4, "0")}.jpg`), await shot(page, n / fps, { format: "jpeg", quality: 90, optimizeForSpeed: true }));
    if (page.errors.length) throw new Error(page.errors.join("\n"));
    await page.close();
  }));
  await writeSound(join(out, "draft.wav"));
  run(["-framerate", String(fps), "-i", join(dir, "%04d.jpg"), "-i", join(out, "draft.wav"), "-vf", "scale=960:-2,format=yuv420p", "-c:v", "libx264", "-crf", "20", "-c:a", "aac", join(out, "draft.mp4")]);
  console.log(join(out, "draft.mp4"));
} else if (what === "film") {
  // One piece a second, shared out between PARTS browsers. A piece that is done is kept, so a stopped
  // render goes on where it was; the folder's name changes with anything that changes the picture.
  const parts = Number(process.env.PARTS ?? 2), out = join(work, "out"), film = fileURLToPath(new URL("film", import.meta.url));
  const made = createHash("sha256").update(process.env.QUALITY ?? "4");
  for (const f of (await readdir(film)).sort()) made.update(await readFile(join(film, f)));
  for (const f of (await readdir(takesDir)).sort()) made.update(await readFile(join(takesDir, f, "take.json"))).update(String((await stat(join(takesDir, f, "take.json"))).mtimeMs));
  const dir = join(out, `pieces-${made.digest("hex").slice(0, 8)}`), piece = (i) => join(dir, `${String(i).padStart(2, "0")}.mkv`);
  await mkdir(dir, { recursive: true });
  const todo = Array.from({ length: LENGTH }, (_, i) => i).filter((i) => !existsSync(piece(i)));
  await Promise.all(Array.from({ length: Math.min(parts, todo.length) }, async () => {
    const page = await openFilm();
    for (let i; (i = todo.shift()) !== undefined; ) {
      // Nearly lossless; the film is encoded once, from the whole.
      const enc = spawn(ffmpeg, ["-v", "error", "-y", "-f", "image2pipe", "-c:v", "mjpeg", "-framerate", String(FPS), "-i", "-", "-c:v", "libx264", "-preset", "veryfast", "-crf", "6", "-pix_fmt", "yuv444p", `${piece(i)}.part.mkv`], { stdio: ["pipe", "inherit", "inherit"] });
      const ended = new Promise((r, j) => enc.on("close", (c) => (c ? j(new Error("ffmpeg failed")) : r())));
      for (let n = i * FPS; n < (i + 1) * FPS; n++) {
        const jpg = await shot(page, n / FPS, { format: "jpeg", quality: 98, optimizeForSpeed: true });
        if (!enc.stdin.write(jpg)) await new Promise((r) => enc.stdin.once("drain", r));
      }
      enc.stdin.end();
      await ended;
      if (page.errors.length) throw new Error(page.errors.join("\n"));
      await rename(`${piece(i)}.part.mkv`, piece(i));
      console.log(`second ${i + 1} done, ${todo.length} waiting`);
    }
    await page.close();
  }));
  await writeSound(join(out, "sound.wav"));
  await writeFile(join(out, "parts.txt"), Array.from({ length: LENGTH }, (_, i) => `file '${piece(i)}'`).join("\n"));
  const input = ["-f", "concat", "-safe", "0", "-i", join(out, "parts.txt"), "-i", join(out, "sound.wav"), "-map", "0:v", "-map", "1:a", "-vf", "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-movflags", "+faststart"];
  run([...input, "-c:v", "libx264", "-profile:v", "high", "-preset", "slow", "-crf", "15", "-r", "60", "-c:a", "aac", "-b:a", "256k", join(out, "romora-showcase.mp4")]);
  // Two passes to a size: under 10 MB, which GitHub takes in a README.
  const small = ["-c:v", "libx264", "-profile:v", "high", "-preset", "slow", "-b:v", "2100k", "-maxrate", "5200k", "-bufsize", "9000k", "-r", "60", "-passlogfile", join(out, "pass")];
  run([...input, ...small, "-pass", "1", "-an", "-f", "null", "-"]);
  run([...input, ...small, "-pass", "2", "-c:a", "aac", "-b:a", "128k", join(out, "romora-showcase-readme.mp4")]);
  // GitHub plays no video file out of a repository, so the README shows this, silent, and links to the film.
  // Every frame whole (cr_threshold 0): kept blocks leave trails on the dark background.
  run(["-i", join(out, "romora-showcase.mp4"), "-an", "-vf", "fps=20,scale=800:-1:flags=lanczos:in_color_matrix=bt709:out_color_matrix=bt601,format=yuv420p", "-c:v", "libwebp", "-cr_threshold", "0", "-q:v", "50", "-compression_level", "5", "-preset", "picture", "-loop", "0", join(out, "romora-showcase-readme.webp")]);
  const page = await openFilm();
  await writeFile(join(out, "poster.png"), await shot(page, Number(process.env.POSTER ?? 25.8), { format: "png" }));
  await page.close();
  for (const f of ["parts.txt", "pass-0.log", "pass-0.log.mbtree"]) await rm(join(out, f), { force: true });
  for (const f of ["romora-showcase.mp4", "romora-showcase-readme.mp4", "romora-showcase-readme.webp", "poster.png"]) console.log(`${join(out, f)}  ${((await readFile(join(out, f))).length / 1e6).toFixed(1)} MB`);
}
site.close();
process.exit(0);
