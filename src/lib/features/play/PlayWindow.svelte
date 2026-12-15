<script lang="ts">
  import { onMount } from "svelte";
  import { api, onGameStatus, type GameStatus } from "$lib/api/api";
  import PlayStatus from "$lib/components/PlayStatus.svelte";

  // The small window Romora shows while a game plays (desktop, play_window.rs): syncing saves,
  // playing, then the result. Romora's main window stays in the background, or closed when a
  // shortcut opened Romora only for this game.
  let game = $state("");
  let name = $state("");
  let status = $state<GameStatus | null>(null);
  let closing: ReturnType<typeof setTimeout> | undefined;

  function show(s: GameStatus | null) {
    status = s;
    if (s?.stage === "finished" && !closing) {
      // Long enough to read; longer when there's a note about the saves.
      closing = setTimeout(() => void api.playWindowDone().catch(() => {}), s.message ? 8000 : 2500);
    }
  }

  onMount(() => {
    const off = onGameStatus((s) => {
      if (!s.setup_only && (!game || s.id === game)) show(s);
    });
    api
      .playWindowState()
      .then((state) => {
        if (!state) return;
        game = state.game;
        name = state.name;
        if (state.status && !status) show(state.status);
      })
      .catch(() => {});
    return () => {
      off();
      clearTimeout(closing);
    };
  });
</script>

<main class="play-window">
  <PlayStatus {status} name={name || "Romora"} fill>
    <div class="actions">
      <button class="btn ghost" onclick={() => void api.showMainWindow().catch(() => {})}>Open Romora</button>
    </div>
  </PlayStatus>
</main>

<style>
  .play-window { height: 100vh; overflow: hidden; user-select: none; cursor: default; }
</style>
