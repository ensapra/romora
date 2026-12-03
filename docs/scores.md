# Community scores

Every game shows all the recomps and emulators that can play it, best first. "Best" comes
from players' votes, stored on GitHub so they are public and need no server of our own.

## How it works

- **One Discussion per catalog entry per game**, in the **Scores** category of this repo.
  Its title is `<catalog id> · <game key>`, for example
  `ares · n64/legend-of-zelda-majoras-mask`, and its body ends with a hidden marker:
  `<!-- romora-score {"entry": "ares", "game": "n64/legend-of-zelda-majoras-mask"} -->`.
  The game key is the RomM platform slug and the title in lowercase words, without
  "the", punctuation or region tags, so different spellings of a title land together.
- **Votes are reactions.** 👍 means it plays the game well, 👎 means it does not. Anyone can
  vote on GitHub directly, or from the game's info panel in Romora.
- **The app creates a Discussion on the first vote** for a pair nobody has voted on yet.
- **The Scores workflow** (`.github/workflows/scores.yml`) runs every hour. It counts the
  reactions with `scripts/tally-scores.mjs` and publishes `scores.json` to the `scores`
  branch. Each GitHub account counts once per entry and game, even across duplicate
  Discussions, and an account that left both 👍 and 👎 is not counted.
- **The app downloads** `https://raw.githubusercontent.com/ensapra/romora/scores/scores.json`
  (no account needed), keeps it for 30 minutes, and falls back to its last copy offline.

## Ranking

A vote is turned into a 0 to 5 score: `5 × 👍 / (👍 + 👎)`. Options are sorted by the
player's preferred ids, then their own picks (below), then the preferred kind (Settings: best rated, recomps or
emulators), then a Bayesian average of the score, so a single 👍 does not beat a hundred
votes at 90%. Votes for this exact game are used when there are any; otherwise the
entry's votes across all games.

## The player's own picks

Nothing here needs a GitHub account. Each option has a ★ favourite button and 👍 / 👎
buttons; both are kept on the device (`picks.json` in the app's config folder) and count
for the player's own ranking at once: favourites and 👍 first, 👎 last, ahead of community
scores.

Signing in with GitHub adds sharing, never a requirement:

- Votes go up as Discussion reactions and count for everyone. Votes made before signing
  in (or while offline) are uploaded on sign-in.
- ★ choices sync between devices through the settings gist ([settings-sync.md](settings-sync.md)),
  merged per entry so the newest choice wins.
- Repos the player already starred on GitHub count as favourites. Romora only reads stars;
  un-★ing one in the app overrides the star without touching GitHub.

## `scores.json`

```json
{
  "updated": "2026-12-03T21:17:00Z",
  "entries": { "ares": { "up": 12, "down": 3 } },
  "games": {
    "n64/legend-of-zelda-majoras-mask": {
      "ares": { "up": 4, "down": 1, "discussion": "D_kwDO...", "url": "https://github.com/..." }
    }
  }
}
```

## Signing in to vote

Romora signs in with GitHub's device flow: the app shows a short code, the player enters it
at github.com/login/device, and the app gets a token for the **Romora GitHub App**. That
app can only read and write Discussions on this repo, read the player's stars (for
favourites) and read and write their gists (for settings sync). It cannot touch their code,
repositories or anything else.

## One-time setup (repo owner)

1. **Turn on Discussions:** repo Settings › General › Features › tick **Discussions**.
2. **Add the category:** Discussions › Categories (pencil icon) › **New category**. Name it
   `Scores`, format **Open-ended discussion**, description "Votes on how well each recomp
   and emulator plays a game. React 👍 or 👎."
3. **Create the GitHub App:** github.com › Settings › Developer settings › GitHub Apps ›
   **New GitHub App**.
   - Name: `Romora Launcher` (`Romora` is reserved), homepage: `https://github.com/ensapra/romora`
   - Callback URL: leave empty. Untick **Expire user authorization tokens**.
   - Tick **Enable Device Flow**.
   - Webhook: untick **Active**.
   - Repository permissions: **Discussions: Read and write**.
   - Account permissions: **Starring: Read-only** and **Gists: Read and write**.
   - Nothing else.
   - Where can it be installed: **Only on this account**.
   - Create it, then **Install App** › only `ensapra/romora`.
4. **Give the app its client id:** copy the **Client ID** from the app's page (starts with
   `Iv`). In the repo: Settings › Secrets and variables › Actions › **Variables** ›
   New repository variable `ROMORA_GITHUB_CLIENT_ID`. The next release builds it in.
   It is public by design; no client secret is needed.
5. Run the **Scores** workflow once by hand (Actions › Scores › Run workflow) to create the
   `scores` branch.

Until step 4 is done, the app still ranks by scores but shows "Voting is not open yet".
