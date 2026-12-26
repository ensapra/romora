// Handhelds with two screens, such as the AYN Thor: Romora on one, the picked game's art on the
// other (src-tauri/src/second_screen.rs). The game shown is the one open, else the last card the
// controller, a key or a touch was on.
import { api, picture, type ArtScreen, type Game, type SecondScreen } from "$lib/api/api";
import { platform } from "$lib/platform/platform.svelte";
import { firstPicture, isWallpaper } from "$lib/utils/firstPicture";
import { byRecentPlay } from "$lib/utils/order";
import { boxartUrls, snapUrls } from "./coverUrls.svelte";
import { lib } from "./state.svelte";
import { wallpaperUrls } from "./wallpapers.svelte";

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
  const cover = $derived(game ? (boxartUrls(game.platform, game.name)[0] ?? null) : null);

  $effect(() => {
    if (!id) return;
    const [forId, forTitle, forLine, forCover, wallpapers, screenshots] = [id, title, line, cover, wide, snaps];
    const stops: (() => void)[] = [];
    const send = (wallpaper: string | null) =>
      void api.showGameArt({ id: forId, title: forTitle, line: forLine, wallpaper, cover: forCover }).catch(() => {});
    // A wallpaper, else a screenshot, else its cover. The wait lets quick scrolling pass by.
    const timer = setTimeout(() => {
      stops.push(firstPicture(wallpapers, isWallpaper, (url) => {
        if (url) return send(url);
        stops.push(firstPicture(screenshots, (i) => i.naturalWidth > i.naturalHeight, send, picture));
      }, picture));
    }, 150);
    return () => {
      clearTimeout(timer);
      for (const stop of stops) stop();
    };
  });
}
