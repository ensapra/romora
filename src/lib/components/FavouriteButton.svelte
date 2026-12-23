<script lang="ts">
  // The star of a port or emulator: a favourite is always ranked first. The choice is saved here and
  // synced with the player's settings; when saving fails the star goes back and `onError` says why.
  import { api } from "$lib/api/api";

  let { id, on = $bindable(false), onError }: { id: string; on?: boolean; onError: (message: string) => void } = $props();

  async function toggle() {
    on = !on;
    try {
      await api.setFavourite(id, on);
      window.dispatchEvent(new Event("romora-prefs")); // settings sync picks it up
    } catch (e) {
      on = !on;
      onError(String(e));
    }
  }
</script>

<button class="star" class:on aria-label="Favourite" aria-pressed={on} title="Favourite: always ranked first for you" onclick={toggle}>{on ? "★" : "☆"}</button>
