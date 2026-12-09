// Global search: forgiving matching across library games, recomps and emulators.
// Pure functions only, so it can be tested without the UI.
import type { Game, StoreItem } from "$lib/api/api";
import { consoleName, consoleTerms } from "./consoles";

export type ResultKind = "game" | "recomp" | "emulator";

export type Result = {
  kind: ResultKind;
  id: string;
  title: string;
  /** Console names (games, emulators) or the games a recomp ports. */
  detail: string;
  /** Downloaded game or installed app. */
  ready: boolean;
  score: number;
};

export type Groups = { games: Result[]; recomps: Result[]; emulators: Result[] };

/** Lowercase, accents and apostrophes dropped, everything else that isn't a letter or digit a single space. */
export function normalize(s: string): string {
  return s
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .replace(/['’`]/g, "")
    .replace(/[^\p{L}\p{N}]+/gu, " ")
    .trim();
}

/** First letter of each word, numbers kept whole: "Super Mario 64" → "sm64". */
export function initials(words: string[]): string {
  return words.map((w) => (/^\d+$/.test(w) ? w : w[0])).join("");
}

/** True when `a` and `b` are at most one edit apart (insert, delete, change or swap two letters). */
export function nearlyEqual(a: string, b: string): boolean {
  if (a === b) return true;
  if (Math.abs(a.length - b.length) > 1) return false;
  let i = 0;
  while (i < a.length && i < b.length && a[i] === b[i]) i++;
  if (a.length === b.length) {
    const rest = (x: string) => x.slice(i + 1);
    if (rest(a) === rest(b)) return true; // changed letter
    return a[i] === b[i + 1] && a[i + 1] === b[i] && a.slice(i + 2) === b.slice(i + 2); // swapped letters
  }
  const [long, short] = a.length > b.length ? [a, b] : [b, a];
  return long.slice(i + 1) === short.slice(i);
}

/** How well one query word fits one text word, 0..1. */
function wordFit(q: string, w: string): number {
  if (w.startsWith(q)) return 1;
  if (q.length >= 3 && w.includes(q)) return 0.75;
  if (q.length >= 4 && (nearlyEqual(q, w) || nearlyEqual(q, w.slice(0, q.length)))) return 0.6;
  return 0;
}

/** Letters of `q` in order inside `t`, close together: a score 0..1, or 0 when spread too thin. */
function subsequence(q: string, t: string): number {
  let best = 0;
  for (let start = t.indexOf(q[0]); start >= 0; start = t.indexOf(q[0], start + 1)) {
    let j = start;
    let k = 0;
    while (j < t.length && k < q.length) {
      if (t[j] === q[k]) k++;
      j++;
    }
    if (k < q.length) break;
    const span = j - start;
    if (span <= q.length * 2.5) best = Math.max(best, q.length / span);
  }
  return best;
}

/**
 * How well `query` matches `text`, 0 (no match) to 1000 (the same).
 * Both are normalized first. Order: exact, prefix, word prefix, contains, initials,
 * every word found (with one typo allowed in longer words), letters in order.
 */
export function matchScore(query: string, text: string): number {
  const q = normalize(query);
  const t = normalize(text);
  if (!q || !t) return 0;
  if (t === q) return 1000;
  if (t.startsWith(q)) return 950 - Math.min(50, t.length - q.length);
  if (t.includes(" " + q)) return 900 - Math.min(50, t.length - q.length);
  if (q.length >= 3 && t.includes(q)) return 820;

  const words = t.split(" ");
  const qc = q.replace(/ /g, "");
  const acro = initials(words);
  if (qc.length >= 2 && acro.startsWith(qc)) return 800;
  if (qc.length >= 3 && acro.includes(qc)) return 720;

  const qWords = q.split(" ");
  const fits = qWords.map((qw) => Math.max(...words.map((w) => wordFit(qw, w))));
  if (fits.every((f) => f > 0)) return Math.round(500 + 200 * (fits.reduce((a, b) => a + b, 0) / fits.length));

  if (qc.length >= 3) {
    const s = subsequence(qc, t.replace(/ /g, ""));
    if (s > 0) return Math.round(200 + 250 * s);
  }
  return 0;
}

type Field = { text: string; weight: number };

/** The best weighted match over an entry's fields, plus every field read as one text (for "zelda n64"). */
function entryScore(query: string, fields: Field[]): number {
  let best = 0;
  for (const f of fields) best = Math.max(best, matchScore(query, f.text) * f.weight);
  // Words spread over several fields: only the "every word found" rule applies.
  if (normalize(query).includes(" ")) {
    const all = matchScore(query, fields.map((f) => f.text).join(" "));
    if (all > 0 && all <= 700) best = Math.max(best, all * 0.8);
  }
  return Math.round(best);
}

const consoleFields = (slug: string, display?: string, weight = 0.55): Field[] =>
  consoleTerms(slug, display).map((text) => ({ text, weight }));

/** Scores below this are noise and left out. */
export const MIN_SCORE = 150;

const byScore = (a: Result, b: Result) =>
  b.score - a.score || Number(b.ready) - Number(a.ready) || a.title.localeCompare(b.title);

/**
 * Searches everything at once. Names count most; aliases nearly as much; a console's names
 * find its games and emulators, ranked below name matches. Results are best first.
 */
export function search(query: string, games: Game[], items: StoreItem[], installed: Set<string>): Groups {
  const out: Groups = { games: [], recomps: [], emulators: [] };
  if (!normalize(query)) return out;

  for (const g of games) {
    const score = entryScore(query, [{ text: g.name, weight: 1 }, ...consoleFields(g.platform, g.platform_name)]);
    if (score >= MIN_SCORE)
      out.games.push({ kind: "game", id: g.id, title: g.name, detail: g.platform_name, ready: g.downloaded, score });
  }

  for (const i of items) {
    const fields: Field[] = [
      { text: i.name, weight: 1 },
      ...(i.aliases ?? []).map((text) => ({ text, weight: 0.95 })),
    ];
    let detail: string;
    const port = i.kind !== "emulator";
    if (port) {
      // A port is found by the game it ports, nearly as well as by its own name.
      for (const g of i.games) fields.push({ text: g.title, weight: 0.9 }, ...consoleFields(g.platform, undefined, 0.45));
      detail = i.games.map((g) => g.title).join(", ");
    } else {
      for (const s of i.systems) fields.push(...consoleFields(s));
      detail = i.systems.map((s) => consoleName(s)).join(" · ");
    }
    const score = entryScore(query, fields);
    if (score < MIN_SCORE) continue;
    const r: Result = { kind: port ? "recomp" : "emulator", id: i.id, title: i.name, detail, ready: installed.has(i.id), score };
    (port ? out.recomps : out.emulators).push(r);
  }

  out.games.sort(byScore);
  out.recomps.sort(byScore);
  out.emulators.sort(byScore);
  return out;
}
