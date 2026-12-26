// Handhelds with two screens, such as the AYN Thor: Romora on one, the picked game's art on the
// other (src-tauri/src/second_screen.rs). The game shown is the one open, else the last card the
// controller, a key or a touch was on.
import { api, picture, type ArtScreen, type Game, type GameArt, type SecondScreen } from "$lib/api/api";
import { platform } from "$lib/platform/platform.svelte";
import { firstPicture, isWallpaper } from "$lib/utils/firstPicture";
import { byRecentPlay } from "$lib/utils/order";
import { boxartUrls, snapUrls, UNANSWERED } from "./coverUrls.svelte";
import { lib } from "./state.svelte";
import { wallpaperUrls } from "./wallpapers.svelte";

/** Quick scrolling passes by games in less than this. */
const SETTLE_MS = 150;
/** The longest the game before stays on the art screen while the new one's pictures are looked for. */
const LOOK_MS = 1_500;

export const secondScreen = $state<SecondScreen & { picked: string | null }>({ available: false, art_on: "off", picked: null });

/** The other screen shows the art, so this one doesn't have to. */
export const artElsewhere = () => secondScreen.available && secondScreen.art_on !== "off";

async function read() {
  Object.assign(secondScreen, await api.secondScreen());
}

export async function setArtScreen(screen: ArtScreen) {
  const before = secondScreen.art_on;
  secondScreen.art_on = screen;
  try {
    await api.setArtScreen(screen);
  } catch (e) {
    if (secondScreen.art_on === screen) secondScreen.art_on = before;
    lib.notice = `Could not change the screens: ${e}`;
  }
}

/** The game a card (or an open game's panel) belongs to. */
function gameAt(target: EventTarget | null): string | null {
  const id = target instanceof Element ? target.closest<HTMLElement>("[data-game-id]")?.dataset.gameId : null;
  return id && lib.games.some((g) => g.id === id) ? id : null;
}

function shownGame(open: string | null): Game | undefined {
  const by = (id: string | null) => (id ? lib.games.find((g) => g.id === id) : undefined);
  return by(open) ?? by(secondScreen.picked) ?? byRecentPlay(lib.games.filter((g) => g.downloaded))[0] ?? lib.games[0];
}

/** Keeps the other screen on the game in view. `open`: the game whose info is open. Call it while
 * a component is set up. */
export function followGameArt(open: () => string | null) {
  $effect(() => {
    if (platform.info.os !== "android") return;
    void read().catch(() => {});
    const pick = (e: Event) => {
      const id = gameAt(e.target);
      if (id) secondScreen.picked = id;
    };
    const screens = () => void read().catch(() => {});
    const back = () => void api.gameArtBack().catch(() => {});
    document.addEventListener("focusin", pick);
    document.addEventListener("pointerdown", pick);
    window.addEventListener("romora-screens", screens);
    window.addEventListener("romora-art-back", back);
    return () => {
      document.removeEventListener("focusin", pick);
      document.removeEventListener("pointerdown", pick);
      window.removeEventListener("romora-screens", screens);
      window.removeEventListener("romora-art-back", back);
    };
  });

  const on = $derived(artElsewhere());
  const game = $derived(on ? shownGame(open()) : undefined);
  // Plain values, so a refresh of the library that changes nothing here doesn't show it again.
  const id = $derived(game?.id);
  const title = $derived(game?.name ?? "");
  const line = $derived(game?.platform_name ?? "");
  const wide = $derived(game ? wallpaperUrls({ console: game.platform, title: game.name, igdb: game.igdb }) : []);
  const snaps = $derived(game ? snapUrls(game.platform, game.name) : []);
  const covers = $derived(game ? boxartUrls(game.platform, game.name) : []);

  /** The games that were in view for SETTLE_MS and for LOOK_MS. */
  let settled = $state<string | null>(null);
  let late = $state<string | null>(null);
  /** What the art screen has now. */
  let sent: GameArt | null = null;

  function send(art: GameArt) {
    const same = sent?.id === art.id && sent.title === art.title && sent.line === art.line;
    // Its cover came after its wallpaper: nothing to see, so don't fade the same picture in again.
    if (same && art.wallpaper && sent?.wallpaper === art.wallpaper) return;
    sent = art;
    void api.showGameArt(art).catch(() => {
      if (sent === art) sent = null;
    });
  }

  $effect(() => {
    settled = late = null;
    if (!id) {
      sent = null;
      return;
    }
    const forId = id;
    const timers = [setTimeout(() => (settled = forId), SETTLE_MS), setTimeout(() => {
      late = forId;
      // Its pictures are slow to come: its name now, never under the game before's art.
      if (sent?.id !== forId) send({ id: forId, title, line, wallpaper: null, cover: covers[0] ?? null });
    }, LOOK_MS)];
    return () => timers.forEach(clearTimeout);
  });

  $effect(() => {
    if (!id || settled !== id) return;
    const base = { id, title, line, cover: covers[0] ?? null };
    const [wallpapers, screenshots] = [wide, snaps];
    const asking = [wide, snaps, covers].includes(UNANSWERED);
    // A lookup that fails never answers, so it is only waited for until `late`.
    const wait = asking && late !== id;
    if (wait && wide === UNANSWERED) return;
    const stops: (() => void)[] = [];
    // A wallpaper, else a screenshot, else its cover.
    stops.push(firstPicture(wallpapers, isWallpaper, (url) => {
      if (url) return send({ ...base, wallpaper: url });
      if (wait) return;
      stops.push(firstPicture(screenshots, (i) => i.naturalWidth > i.naturalHeight, (shot) => {
        // Asked again (Addons changed): what this game shows stays until the answer.
        if (asking && sent?.id === base.id && (sent.wallpaper || !(shot || base.cover))) return;
        send({ ...base, wallpaper: shot });
      }, picture));
    }, picture));
    return () => {
      for (const stop of stops) stop();
    };
  });
}
