<script lang="ts">
  import { onMount } from "svelte";
  import ChoiceControl from "$lib/ui/ChoiceControl.svelte";
  import SettingGroup from "$lib/ui/SettingGroup.svelte";
  import SettingRow from "$lib/ui/SettingRow.svelte";
  import Toggle from "$lib/ui/Toggle.svelte";
  import { api, type ArtScreen, type WindowMode } from "$lib/api/api";
  import { platform } from "$lib/platform/platform.svelte";
  import { prefs, setPref, type ArtFit, type ButtonLayout, type HomeArtShape, type Theme } from "$lib/state/prefs.svelte";
  import { secondScreen, setArtScreen } from "$lib/state/secondScreen.svelte";
  import RevealModeControl from "../RevealModeControl.svelte";
  import SourceOrder from "../SourceOrder.svelte";

  const themes: { id: Theme; label: string }[] = [
    { id: "dark", label: "Dark" },
    { id: "light", label: "Light" },
  ];
  // Which controller's buttons the hints show; Auto follows the pad that's connected.
  const layouts: { id: ButtonLayout; label: string }[] = [
    { id: "auto", label: "Auto" },
    { id: "xbox", label: "Xbox" },
    { id: "playstation", label: "PlayStation" },
    { id: "switch", label: "Switch" },
  ];
  const artShapes: { id: HomeArtShape; label: string }[] = [
    { id: "portrait", label: "Portrait" },
    { id: "square", label: "Square" },
  ];
  const artFits: { id: ArtFit; label: string; hint: string }[] = [
    { id: "crop", label: "Crop", hint: "Fill the card, trimming the edges" },
    { id: "frame", label: "Keep layout", hint: "Show the whole cover at the chosen height" },
    { id: "adapt", label: "Adapt", hint: "Follow the artwork shape at the chosen height" },
  ];
  const homeOptions: { key: "homeTitleMode" | "homeConsoleMode" | "homeTagMode" | "homeActionsMode"; label: string }[] = [
    { key: "homeTitleMode", label: "Title" },
    { key: "homeConsoleMode", label: "Console" },
    { key: "homeTagMode", label: "Port / Emulator" },
    { key: "homeActionsMode", label: "Info and delete" },
  ];
  const windowModes: { id: WindowMode; label: string; hint: string }[] = [
    { id: "fullscreen", label: "Fullscreen", hint: "Games take over the whole screen." },
    { id: "borderless", label: "Borderless", hint: "Games fill the screen in a window without borders, so switching apps is quick." },
    { id: "windowed", label: "Windowed", hint: "Games open in a normal window." },
  ];
  const artScreens: { id: ArtScreen; label: string; hint: string }[] = [
    { id: "main", label: "Main screen", hint: "The top one on the AYN Thor. Romora is on the other." },
    { id: "second", label: "Second screen", hint: "The bottom one on the AYN Thor. Romora is on the other." },
    { id: "off", label: "Off", hint: "Use one screen" },
  ];
  let windowMode = $state<WindowMode>("fullscreen");
  async function setWindowMode(m: WindowMode) {
    const before = windowMode;
    windowMode = m;
    try {
      await api.setWindowMode(m);
    } catch {
      // Only undo when no later choice has replaced this one.
      if (windowMode === m) windowMode = before;
    }
  }
  onMount(() => {
    if (platform.info.os !== "android" && platform.info.os !== "ios") api.windowMode().then((m) => (windowMode = m)).catch(() => {});
  });
</script>

<SettingGroup>
  <SettingRow>
    {#snippet caption()}<span>Theme</span>{/snippet}
    <ChoiceControl label="Theme" options={themes} value={prefs.theme} onchange={(value) => setPref("theme", value)} />
  </SettingRow>
  <!-- Which controller's buttons the hints show; Auto follows the pad that's connected. -->
  <SettingRow>
    {#snippet caption()}<span>Button icons</span>{/snippet}
    <ChoiceControl label="Button icons" options={layouts} value={prefs.buttonLayout} onchange={(value) => setPref("buttonLayout", value)} />
  </SettingRow>
  <Toggle checked={prefs.controllerRumble} onclick={() => setPref("controllerRumble", !prefs.controllerRumble)}>Controller vibration</Toggle>
</SettingGroup>
{#if secondScreen.available}
<SettingGroup heading="Two screens">
  <SettingRow>
    {#snippet caption()}<span>Game art and games on<span class="muted sub">Romora is on the other screen</span></span>{/snippet}
    <ChoiceControl label="Game art and games on" options={artScreens} value={secondScreen.art_on} onchange={setArtScreen} />
  </SettingRow>
</SettingGroup>
{/if}
<SettingGroup heading="Game grid">
  <SettingRow>
    {#snippet caption()}<span>Artwork shape</span>{/snippet}
    <ChoiceControl label="Artwork shape" options={artShapes} value={prefs.homeArtShape} onchange={(value) => setPref("homeArtShape", value)} />
  </SettingRow>
  <SettingRow>
    {#snippet caption()}<span title="If artwork doesn't fit the card">Artwork fit</span>{/snippet}
    <ChoiceControl label="If artwork doesn't fit" options={artFits} value={prefs.artFit} onchange={(value) => setPref("artFit", value)} />
  </SettingRow>
  <SettingRow>
    {#snippet caption()}<label for="cover-height">Cover height · {prefs.coverSize}</label>{/snippet}
    <input id="cover-height" class="slider" type="range" min="1" max="10" step="1" aria-label="Cover height" aria-valuetext={`${prefs.coverSize} of 10`} value={prefs.coverSize} oninput={(e) => setPref("coverSize", Number(e.currentTarget.value))} />
  </SettingRow>
  {#each homeOptions as option (option.key)}
    <RevealModeControl label={option.label} value={prefs[option.key]} onchange={(value) => setPref(option.key, value)} />
  {/each}
</SettingGroup>
<SettingGroup heading="Info">
  <Toggle checked={prefs.infoWallpaper} onclick={() => setPref("infoWallpaper", !prefs.infoWallpaper)}>
    <span>Banner wallpaper<span class="muted sub">A blurred, darkened banner behind a game's or port's info</span></span>
  </Toggle>
</SettingGroup>
{#if platform.info.os !== "android" && platform.info.os !== "ios"}
<SettingGroup heading="Games">
  <SettingRow>
    {#snippet caption()}<span title="Applies to emulators and ports that can be told">Game window</span>{/snippet}
    <ChoiceControl label="Game window" options={windowModes} value={windowMode} onchange={setWindowMode} />
  </SettingRow>
</SettingGroup>
{/if}
<SettingGroup heading="Covers">
  <SourceOrder kind="artwork" label="Asked in this order" />
</SettingGroup>


<SettingGroup heading="Home wallpaper">
  <p class="muted small">Landscape artwork from SteamGridDB, IGDB and ScreenScraper. Set up each source in Addons. When none has a wallpaper, Home uses a gradient.</p>
  <SourceOrder kind="wallpapers" label="Wallpaper sources" />
</SettingGroup>
