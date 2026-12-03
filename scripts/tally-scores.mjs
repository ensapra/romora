// Tallies community votes into scores.json.
//
// Every Discussion in the "Scores" category is one catalog entry for one game, marked in
// its body with  <!-- romora-score {"entry": "...", "game": "platform/title-key"} -->.
// 👍 and 👎 reactions are the votes. A GitHub account counts once per entry and game, even
// if duplicate Discussions exist, and an account that left both reactions is not counted.
//
//   GITHUB_TOKEN=... node scripts/tally-scores.mjs [--out scores.json] [--repo owner/name]

import { writeFileSync } from "node:fs";

const args = process.argv.slice(2);
const opt = (name, fallback) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : fallback;
};
const out = opt("--out", "scores.json");
const [owner, name] = opt("--repo", process.env.GITHUB_REPOSITORY ?? "ensapra/romora").split("/");
const CATEGORY = "scores";
const MARKER = /<!--\s*romora-score\s+(\{.*?\})\s*-->/s;

const token = process.env.GITHUB_TOKEN;
if (!token) {
  console.error("GITHUB_TOKEN is required");
  process.exit(1);
}

async function gql(query, variables) {
  for (let attempt = 1; ; attempt++) {
    const r = await fetch("https://api.github.com/graphql", {
      method: "POST",
      headers: { Authorization: `Bearer ${token}`, "Content-Type": "application/json", "User-Agent": "romora-scores" },
      body: JSON.stringify({ query, variables }),
    });
    const body = await r.json().catch(() => ({}));
    if (r.ok && !body.errors) return body.data;
    if (attempt >= 4) throw new Error(`GitHub GraphQL ${r.status}: ${JSON.stringify(body.errors ?? body)}`);
    await new Promise((res) => setTimeout(res, attempt * 5000));
  }
}

const REACTIONS = `
  up: reactions(content: THUMBS_UP, first: 100, after: $upAfter) {
    pageInfo { hasNextPage endCursor } nodes { user { login } } }
  down: reactions(content: THUMBS_DOWN, first: 100, after: $downAfter) {
    pageInfo { hasNextPage endCursor } nodes { user { login } } }`;

const { repository } = await gql(
  `query($o: String!, $n: String!) { repository(owner: $o, name: $n) {
     hasDiscussionsEnabled discussionCategories(first: 50) { nodes { id slug } } } }`,
  { o: owner, n: name },
);
if (!repository.hasDiscussionsEnabled) {
  console.error(`Discussions are turned off for ${owner}/${name}. Turn them on in the repository settings.`);
  process.exit(1);
}
const category = repository.discussionCategories.nodes.find((c) => c.slug === CATEGORY);
if (!category) {
  console.error(`No "${CATEGORY}" Discussion category in ${owner}/${name}. Create one named "Scores".`);
  process.exit(1);
}

// Every Discussion in the category, oldest first so the first one becomes the canonical one.
const discussions = [];
for (let after = null; ; ) {
  const data = await gql(
    `query($o: String!, $n: String!, $c: ID!, $after: String, $upAfter: String, $downAfter: String) {
       repository(owner: $o, name: $n) {
         discussions(categoryId: $c, first: 50, after: $after, orderBy: { field: CREATED_AT, direction: ASC }) {
           pageInfo { hasNextPage endCursor }
           nodes { id url body ${REACTIONS} } } } }`,
    { o: owner, n: name, c: category.id, after, upAfter: null, downAfter: null },
  );
  const page = data.repository.discussions;
  discussions.push(...page.nodes);
  if (!page.pageInfo.hasNextPage) break;
  after = page.pageInfo.endCursor;
}

// Rarely a Discussion has more than 100 of one reaction; fetch the rest.
async function allLogins(d, kind) {
  const logins = d[kind].nodes.map((n) => n.user?.login).filter(Boolean);
  let info = d[kind].pageInfo;
  while (info.hasNextPage) {
    const vars = { id: d.id, upAfter: null, downAfter: null, [`${kind}After`]: info.endCursor };
    const data = await gql(
      `query($id: ID!, $upAfter: String, $downAfter: String) { node(id: $id) { ... on Discussion { ${REACTIONS} } } }`,
      vars,
    );
    logins.push(...data.node[kind].nodes.map((n) => n.user?.login).filter(Boolean));
    info = data.node[kind].pageInfo;
  }
  return logins;
}

const valid = (s, re) => typeof s === "string" && re.test(s);
const pairs = new Map(); // "game\u0000entry" -> { game, entry, discussion, url, voters: Map<login, Set> }
let skipped = 0;
for (const d of discussions) {
  let key;
  try {
    key = JSON.parse(MARKER.exec(d.body)?.[1] ?? "null");
  } catch {
    key = null;
  }
  if (!key || !valid(key.entry, /^[a-z0-9][a-z0-9-]*$/) || !valid(key.game, /^[a-z0-9-]+\/[\p{L}\p{N}-]*$/u)) {
    skipped++;
    continue;
  }
  const id = `${key.game}\u0000${key.entry}`;
  if (!pairs.has(id)) pairs.set(id, { ...key, discussion: d.id, url: d.url, voters: new Map() });
  const pair = pairs.get(id);
  for (const kind of ["up", "down"]) {
    for (const login of await allLogins(d, kind)) {
      if (!pair.voters.has(login)) pair.voters.set(login, new Set());
      pair.voters.get(login).add(kind);
    }
  }
}

const entries = {};
const games = {};
for (const p of [...pairs.values()].sort((a, b) => (a.game + a.entry).localeCompare(b.game + b.entry))) {
  let up = 0;
  let down = 0;
  for (const kinds of p.voters.values()) {
    if (kinds.size !== 1) continue;
    kinds.has("up") ? up++ : down++;
  }
  (games[p.game] ??= {})[p.entry] = { up, down, discussion: p.discussion, url: p.url };
  const e = (entries[p.entry] ??= { up: 0, down: 0 });
  e.up += up;
  e.down += down;
}

const sorted = (o) => Object.fromEntries(Object.entries(o).sort(([a], [b]) => a.localeCompare(b)));
writeFileSync(out, JSON.stringify({ updated: new Date().toISOString(), entries: sorted(entries), games: sorted(games) }, null, 2) + "\n");
console.log(`${discussions.length} discussions, ${pairs.size} game and entry pairs, ${skipped} skipped. Wrote ${out}.`);
