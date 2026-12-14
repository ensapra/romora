// Whether two game titles name the same game: exactly what the core does in
// src-tauri/src/titles.rs (read its docs); both test against src-tauri/src/title_cases.json.

const FOLD_FROM = "àáâãäåāăąçćčďèéêëēĕėęěìíîïīĭįñńňòóôõöøōŏőùúûüūŭůűųýÿźżž";
const FOLD_TO = "aaaaaaaaacccdeeeeeeeeeiiiiiiinnnooooooooouuuuuuuuuyyzzz";
/** Roman numerals read as numbers. Not "i" (a word) or "x" (Mega Man X isn't Mega Man 10). */
const ROMAN = ["ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "", "xi", "xii", "xiii", "xiv", "xv", "xvi", "xvii", "xviii", "xix"];
const ARTICLES = new Set(["the", "a", "an"]);

const fold = (c: string) => {
  const i = [...FOLD_FROM].indexOf(c);
  return i < 0 ? c : [...FOLD_TO][i];
};

/** The key two titles of the same game share. */
export function titleKey(title: string): string {
  let plain = "";
  let depth = 0;
  for (const c of title) {
    if ("([{".includes(c)) depth++;
    else if (")]}".includes(c)) depth = Math.max(0, depth - 1);
    else if (depth === 0) plain += c;
  }
  plain = plain.replaceAll("&", " and ");
  let out = "";
  for (const part of plain.split(/[:,;/|]/).flatMap((p) => p.split(" - "))) {
    const words = part
      .split(/[^\p{L}\p{N}'’]/u)
      .map((w) => [...w.replace(/[^\p{L}\p{N}]/gu, "").toLowerCase()].map(fold).join(""))
      .filter((w) => w);
    const start = words.length && ARTICLES.has(words[0]) ? 1 : 0;
    const end = words.length > start && ARTICLES.has(words[words.length - 1]) ? words.length - 1 : words.length;
    for (const w of words.slice(start, Math.max(start, end))) {
      const i = w ? ROMAN.indexOf(w) : -1;
      out += i < 0 ? w : String(i + 2);
    }
  }
  return out;
}

/** Whether two titles name the same game. */
export const sameTitle = (a: string, b: string) => {
  const k = titleKey(a);
  return k !== "" && k === titleKey(b);
};
