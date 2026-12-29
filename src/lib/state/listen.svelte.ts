// Follows what the core announces: downloads, installs, games starting and ending, synced saves.
import { api, onDownloadsChanged, onFinished, onGamesChanged, onGameStatus, onProgress, onSavesSynced, onSaveQuestion } from "$lib/api/api";
import { lib, loadApps, loadGames, patchGame } from "./state.svelte";
import { advance, askAboutClash } from "./installs.svelte";
import { jobFor, loadDownloads, setJobs } from "./downloads.svelte";
import { absorbSaveReport, settleSaves } from "./gameSaves.svelte";
import { onStatus } from "./play.svelte";

let listening = false;

export function listen() {
  if (listening) return;
  listening = true;
  onSavesSynced((r) => absorbSaveReport(r));
  onSaveQuestion((q) => void settleSaves(q.game_id, lib.games.find((g) => g.id === q.game_id)?.name ?? "This game", q));
  loadDownloads();
  onDownloadsChanged(setJobs);
  onProgress((p) => {
    lib.progress[p.id] = p.total > 0 ? p.received / p.total : 0;
    const j = jobFor(p.id);
    if (j) {
      j.received = p.received;
      j.total = p.total;
      if (p.speed !== undefined) j.speed = p.speed;
      if (p.eta !== undefined) j.eta = p.eta;
      if (p.step) j.step = p.step;
    }
  });
  onGameStatus(onStatus);
  onGamesChanged(() => void loadGames());
  // On Android, emulators are installed and removed on Android's own screens; coming back to
  // Romora picks up what changed there.
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible") void loadApps();
  });
  api.runningGame().then((id) => {
    if (id && !lib.playing) lib.playing = { id, stage: "running", with: null, message: null, minutes: null };
  }).catch(() => {});
  onFinished((f) => {
    delete lib.progress[f.id];
    if (f.clash) askAboutClash(f.id);
    else if (f.error) {
      lib.notice = `Download failed: ${f.error}`;
    }
    if (f.error || f.cancelled) {
      // A failed or cancelled part stops the whole install it belonged to.
      for (const [id, i] of Object.entries(lib.installs))
        if (id === f.id || (i.app && `app:${i.app}` === f.id)) delete lib.installs[id];
      return;
    }
    if (f.id.startsWith("app:")) {
      loadApps();
      for (const [id, i] of Object.entries(lib.installs))
        if (i.app && `app:${i.app}` === f.id) {
          i.appDone = true;
          // Seen filling only if the game was already done.
          i.have = i.romDone ? 1 : 0;
          advance(id);
        }
    } else if (lib.installs[f.id]) {
      lib.installs[f.id].romDone = true;
      advance(f.id);
    } else {
      patchGame(f.id, { downloaded: true });
    }
  });
}
