<script lang="ts">
  import Loading from "$lib/ui/Loading.svelte";
  // The info window for a port or an emulator, laid out like a game's: a header that stays put
  // (back, name, favourite, install), then what it is, its versions and where it comes from.
  import { onMount } from "svelte";
  import { api, openUrl, type AppVersion, type Scan, type StoreItem } from "$lib/api/api";
  import { consoleName } from "$lib/utils/consoles";
  import { focusFirst, onAction } from "$lib/state/gamepad.svelte";
  import { kindLabel, portGames, sameGame, shortVersions } from "$lib/utils/ports";
  import { installApp, lib, prepareGame, uninstallApp } from "$lib/state/state.svelte";
  import { downloadable, nav } from "$lib/state/catalog.svelte";
  import StoreArt from "$lib/components/StoreArt.svelte";
  import RemoveFromDevice from "$lib/components/RemoveFromDevice.svelte";

  let {
    item,
    canInstall = true,
    onClose,
  }: { item: StoreItem; canInstall?: boolean; onClose: () => void } = $props();

  const port = $derived(item.kind !== "emulator");
  // Never more than its Addons give: an entry Romora can't install here says why.
  const support = $derived(item.support);
  /** Null until checked: whether its newest release has a file for this device. */
  let hasFile = $state<boolean | null>(null);
  const installable = $derived(canInstall && support?.install !== false && hasFile !== false);
  const app = $derived(lib.apps.find((a) => a.id === item.id));
  const progress = $derived(lib.progress[`app:${item.id}`]);
  const consoles = $derived(port ? [...new Set(item.games.map((g) => g.platform))] : item.systems);

  let versions = $state<AppVersion[] | null>(null);
  /** The newest stable release (the list is newest first), tagged "Latest". */
  const latestStable = $derived(versions?.findIndex((v) => v.channel === "stable") ?? -1);
  /** The whole list, after "Show more". */
  let allVersions = $state(false);
  let scan = $state<Scan | null>(null);
  let sha = $state<string | null>(null);
  let favourite = $state(false);
  let confirmAnyway = $state(false);
  let busy = $state<string | null>(null);
  let error = $state("");

  async function refresh() {
    try {
      versions = await api.appVersions(item.id);
    } catch (e) {
      error = String(e);
      versions = [];
    }
  }

  /** The player's copies of the games this port plays: with one, a single press gets the game
   * and the port together and sets them up. */
  const mine = $derived(portGames(item, lib.games));
  const withGame = $derived(mine.find((g) => !g.downloaded) ?? mine[0]);

  onMount(() => {
    const previous = document.activeElement as HTMLElement | null;
    downloadable(item.id).then((ok) => (hasFile = ok));
    refresh();
    api.resolveDownload(item.id).then((d) => ((scan = d.scan), (sha = d.sha256))).catch(() => {});
    api.favouriteChoices().then((c) => (favourite = !!c[item.id]?.on)).catch(() => {});
    queueMicrotask(() => focusFirst());
    const off = onAction((a) => {
      if (a === "back") {
        onClose();
        return true;
      }
    });
    return () => {
      off();
      previous?.focus({ preventScroll: true });
    };
  });
  // A finished install shows up in the list.
  $effect(() => {
    void app?.version;
    refresh();
  });

  async function toggleFavourite() {
    favourite = !favourite;
    try {
      await api.setFavourite(item.id, favourite);
      window.dispatchEvent(new Event("romora-prefs")); // settings sync picks it up
    } catch (e) {
      favourite = !favourite;
      error = String(e);
    }
  }

  async function install() {
    if (scan?.status === "flagged" && !confirmAnyway) {
      confirmAnyway = true;
      return;
    }
    confirmAnyway = false;
    // With the game in the player's library, both come together and are set up.
    if (withGame && !(scan?.status === "flagged")) await prepareGame(withGame, item.id, item.name);
    else await installApp(item.id, item.name, scan?.status === "flagged" ? sha : null);
  }

  async function run(v: AppVersion, what: "install" | "use" | "remove") {
    busy = v.version;
    error = "";
    try {
      if (what === "install") await api.installAppVersion(item.id, v.version);
      else if (what === "use") await api.useAppVersion(item.id, v.version);
      else await api.removeAppVersion(item.id, v.version);
      await refresh();
    } catch (e) {
      error = String(e);
    } finally {
      busy = null;
    }
  }

  function scanLine(s: Scan): string {
    const of = `${s.flagged} of ${s.engines} engines`;
    switch (s.status) {
      case "clean":
        return `Clean on VirusTotal (${s.engines} engines)`;
      case "caution":
        return `${of} flag it on VirusTotal, often a false positive`;
      case "flagged":
        return `${of} flag it as malicious on VirusTotal`;
      case "pending":
        return "VirusTotal scan in progress";
      default:
        return "Not checked on VirusTotal yet";
    }
  }
  const when = (secs: number | null) =>
    secs ? new Date(secs * 1000).toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" }) : "";
  const mb = (n: number | null) => (n ? `${Math.max(1, Math.round(n / 1024 / 1024))} MB` : "");
  /** Its code repository, shown on its own row. */
  const repoLink = $derived.by(() => {
    const repo = item.source?.repo;
    return repo ? { label: repo, url: `https://${item.source?.gitlab ? "gitlab.com" : (item.source?.forge ?? "github.com")}/${repo}` } : null;
  });
  /** Every other place it is listed: each source's page and its website, once each. */
  const links = $derived.by(() => {
    const out: { label: string; url: string }[] = [];
    for (const s of item.sources ?? []) if (s.page) out.push({ label: s.addon_name, url: s.page });
    if (item.homepage) out.push({ label: item.homepage.replace(/^https?:\/\//, "").replace(/\/$/, ""), url: item.homepage });
    return out.filter((l, i) => l.url !== repoLink?.url && out.findIndex((o) => o.url === l.url) === i);
  });
  const installTitle = $derived(withGame && !withGame.downloaded ? `Get ${withGame.name} and ${item.name}` : `Install ${item.name}`);
</script>

<div class="modal-scrim" onclick={onClose} role="presentation"></div>
<div class="panel modal" role="dialog" aria-label={item.name} data-nav-scope>
  <header class="head">
    <div class="title-row">
      <button class="back-arrow" onclick={onClose} aria-label="Close" title="Back">
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="m14 6-6 6 6 6M8 12h12" /></svg>
      </button>
      <!-- An emulator's icon sits with its name, like an app; a port's picture goes below. -->
      {#if !port}<span class="app-icon"><StoreArt {item} ribbon={false} /></span>{/if}
      <h2>{item.name}</h2>
      <button class="star" class:on={favourite} aria-label="Favourite" aria-pressed={favourite} title="Favourite: always ranked first for you" onclick={toggleFavourite}>{favourite ? "★" : "☆"}</button>
      {#if progress !== undefined}
        <span class="pct" role="status">{Math.round(progress * 100)}%</span>
      {:else if !app && installable}
        <button class="btn primary play-icon" class:danger={confirmAnyway} data-primary onclick={install} aria-label={confirmAnyway ? "Install anyway" : installTitle} title={confirmAnyway ? "Flagged by VirusTotal: click again to install anyway" : installTitle}>
          <svg viewBox="0 0 24 24" aria-hidden="true" class="stroke"><path d="M12 4v11m0 0l-4.5-4.5M12 15l4.5-4.5M5 19h14" /></svg>
        </button>
      {/if}
    </div>
    {#if port && item.games.length}
      <!-- The game it ports: opens the Store on every port of that game. -->
      <button class="game-link" onclick={() => (nav.store = item.games[0].title)} title="Every port of {item.games[0].title}">{item.games[0].title}{item.games.length > 1 ? ` +${item.games.length - 1}` : ""}</button>
    {/if}
    <div class="meta">
      <p class="muted">{kindLabel(item)} · {consoles.map(consoleName).join(", ")}</p>
      {#if app}<span class="ok">Installed · {app.version}</span>{/if}
    </div>
    {#if hasFile === false && support?.install !== false}<p class="muted small">Its newest release has no file for this device yet.</p>{/if}
    {#if confirmAnyway}<p class="warn small">VirusTotal flags this file. Press install again to install it anyway.</p>{/if}
    {#if progress !== undefined}<div class="bar"><span style="width: {Math.round(progress * 100)}%"></span></div>{/if}
  </header>

  <div class="layout">
    <div class="col">
      {#if port}<div class="art"><StoreArt {item} ribbon={false} /></div>{/if}
      {#if port}
        <section aria-label="Games">
          <h3 class="section-title">{item.games.length === 1 ? "Game" : "Games"}</h3>
          <ul class="facts games">
            {#each item.games as g (g.title + g.platform)}
              {@const have = mine.find((m) => sameGame(g, m))}
              <li>
                <span>{g.title} <span class="muted">· {consoleName(g.platform)}</span></span>
                {#if have?.downloaded}<button class="linkish ok" onclick={() => (nav.game = have.id)}>On this device</button>
                {:else if have}<button class="linkish ok" onclick={() => (nav.game = have.id)}>In your library</button>
                {:else}<span class="muted">Not in your library</span>{/if}
              </li>
            {/each}
          </ul>
          {#if withGame && !withGame.downloaded && installable && !app}
            <p class="muted small">Install gets {withGame.name} from your library too, and sets both up.</p>
          {:else if !mine.length}
            <p class="muted small">You need your own copy of the game{item.requires ? `: ${item.requires}` : ""}.</p>
          {/if}
        </section>
      {/if}
      <section aria-label="About">
        <h3 class="section-title">About</h3>
        <p class="desc">{item.description ?? ""}</p>
        {#if item.requires && !port}<p class="muted small">You need: {item.requires}</p>{/if}
        {#if support}
          <ul class="support" aria-label="What Romora does with it">
            <li class:no={!support.install}>{support.install ? "Installs and updates here" : "Can't be installed here"}</li>
            <li class:no={support.launch === "no"}>{support.launch === "direct" ? "Play starts the game" : support.launch === "program" ? "Play opens the program; pick your game there" : "Romora can't start it"}</li>
            <li class:no={!support.configure}>{support.configure ? "Set up for you" : "No setup from Romora"}</li>
            <li class:no={!support.saves}>{support.saves ? "Saves sync with RomM" : "Saves don't sync"}</li>
          </ul>
          {#each support.notes as note (note)}<p class="muted small">{note}</p>{/each}
        {/if}
        {#if item.manual_steps?.length}
          <details class="small"><summary>Steps by hand after installing</summary><ol>{#each item.manual_steps as step (step)}<li>{step}</li>{/each}</ol></details>
        {/if}
        <div class="tags">
          {#if item.ai}<span class="tag" title="Its source says it was made {item.ai === 'generated' ? 'mostly' : 'partly'} with AI">{item.ai === "generated" ? "AI-generated" : "AI-assisted"}</span>{/if}
          {#if !port}
            {#each item.systems as s (s)}<span class="tag">{consoleName(s)}</span>{/each}
          {/if}
        </div>
      </section>
    </div>
    <div class="col">
      <section aria-label="Versions">
        <h3 class="section-title">Versions</h3>
        {#if versions === null}
          <Loading />
        {:else}
          <ul class="versions">
            {#each allVersions ? versions : shortVersions(versions) as v (v.version)}
              <li class:current={v.current}>
                <div class="v-name">
                  <strong>{v.version}</strong>
                  <span class="muted small">
                    {#if v.channel !== "stable"}<span class="channel">{v.channel === "nightly" ? "Nightly" : "Pre-release"}</span>{:else if v === versions[latestStable]}<span class="channel latest">Latest</span>{/if}
                    {[when(v.published), mb(v.size)].filter(Boolean).join(" · ")}
                  </span>
                </div>
                {#if v.current}
                  <span class="ok small in-use">In use</span>
                {:else if v.installed}
                  <button class="btn compact-btn" disabled={busy === v.version} onclick={() => run(v, "use")}>Use</button>
                  <button class="btn ghost compact-btn" disabled={busy === v.version} onclick={() => run(v, "remove")} aria-label="Remove {v.version}">Remove</button>
                {:else if installable}
                  <button class="btn ghost compact-btn" disabled={busy === v.version} onclick={() => run(v, "install")}>Install</button>
                {/if}
              </li>
            {/each}
          </ul>
          {#if !allVersions && shortVersions(versions).length < versions.length}
            <button class="btn ghost compact-btn more" onclick={() => (allVersions = true)}>Show more ({versions.length - shortVersions(versions).length})</button>
          {/if}
        {/if}
        {#if error}<p class="error small">{error}</p>{/if}
      </section>
      <section aria-label="Source">
        <h3 class="section-title">Source</h3>
        <div class="facts">
          {#if scan}
            <div>
              <span class="muted">Safety</span>
              {#if scan.link}<button class="linkish vt {scan.status}" onclick={() => openUrl(scan!.link!)}>{scanLine(scan)}</button>{:else}<span class="vt {scan.status}">{scanLine(scan)}</span>{/if}
            </div>
          {/if}
          {#if item.sources?.length}<div><span class="muted">Listed by</span><span>{item.sources.map((x) => x.addon_name).join(", ")}</span></div>{/if}
          {#if item.rating?.score}<div><span class="muted">Players' rating</span><span>★ {item.rating.score.toFixed(1)}{item.rating.count ? ` (${item.rating.count})` : ""}</span></div>{/if}
          {#if repoLink}
            <div class="links">
              <span class="muted">Repository</span>
              <span class="link-list"><button class="linkish" onclick={() => openUrl(repoLink!.url)}>{repoLink.label}</button></span>
            </div>
          {/if}
          {#if links.length}
            <div class="links">
              <span class="muted">{links.length === 1 ? "Link" : "Links"}</span>
              <span class="link-list">{#each links as l (l.url)}<button class="linkish" onclick={() => openUrl(l.url)}>{l.label}</button>{/each}</span>
            </div>
          {/if}
        </div>
      </section>
      {#if app}
        <RemoveFromDevice name={item.name} note="Your games and saves stay." busy={lib.removing[item.id]} onRemove={() => uninstallApp(item.id, item.name)} />
      {/if}
    </div>
  </div>
</div>

<style>
  .modal-scrim {
    z-index: 30; /* over the phone tab bar */
  }
  .panel {
    --pad: 24px;
    z-index: 31;
    width: min(860px, calc(100% - 32px));
    max-height: calc(100% - var(--titlebar, 0px) - 48px);
    padding: 0 var(--pad) var(--pad);
    border: 1px solid var(--line);
    container-type: inline-size;
  }
  /* Like a game's info: the header stays while the rest scrolls under it. */
  .head {
    position: sticky;
    top: 0;
    z-index: 3;
    margin: 0 calc(-1 * var(--pad));
    padding: var(--pad) var(--pad) 14px;
    background: var(--surface);
    box-shadow: 0 1px 0 var(--line);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .title-row {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  h2 {
    margin: 0;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .star {
    flex: none;
    width: 34px;
    height: 34px;
    border: 0;
    border-radius: 8px;
    background: none;
    color: var(--muted);
    font-size: 1.2rem;
  }
  .star:hover { background: var(--surface-2); }
  .star.on { color: #f5c542; }
  .pct {
    margin-left: auto;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .play-icon.danger { background: var(--danger); border-color: var(--danger); }
  .meta {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }
  .meta p { margin: 0; }
  .ok { color: var(--accent); font-weight: 600; font-size: 0.85rem; }
  .warn { margin: 0; color: var(--danger); }
  .bar { height: 4px; border-radius: 999px; background: var(--line); overflow: hidden; }
  .bar span { display: block; height: 100%; background: var(--accent); transition: width 0.3s; }

  .layout {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 24px;
    padding-top: 20px;
  }
  @container (min-width: 620px) {
    .layout { grid-template-columns: minmax(0, 1.1fr) minmax(0, 1fr); }
  }
  .col {
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-width: 0;
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  h3 { margin: 0; }
  .support { list-style: none; margin: 8px 0 0; padding: 0; display: grid; gap: 4px; font-size: .9rem; }
  .support li::before { content: "✓ "; color: var(--accent); }
  .support li.no { color: var(--muted); }
  .support li.no::before { content: "– "; color: var(--muted); }
  .link-list { display: flex; flex-direction: column; align-items: flex-end; gap: 4px; }
  .games { list-style: none; margin: 0; }
  .games li { display: flex; justify-content: space-between; align-items: baseline; gap: 12px; padding: 9px 0; font-size: 0.85rem; }
  .games li > :last-child { flex: none; }
  .games li + li { border-top: 1px solid var(--line); }
  .art {
    position: relative;
    aspect-ratio: 16 / 9;
    border-radius: var(--radius);
    overflow: hidden;
    background: var(--surface-2);
  }
  .app-icon {
    flex: none;
    width: 44px;
    height: 44px;
  }
  .app-icon :global(.icon) { width: 100%; height: 100%; filter: none; }
  .desc { margin: 0; line-height: 1.5; }
  .small { font-size: 0.85rem; margin: 0; }
  .tags { display: flex; flex-wrap: wrap; gap: 6px; }
  /* Same chips as a game's genres. */
  .tag { padding: 4px 10px; border-radius: 999px; background: var(--surface-2); font-size: 0.8rem; color: var(--muted); }

  .versions {
    list-style: none;
    margin: 0;
    padding: 2px 12px;
    border-radius: 12px;
    background: var(--surface-2);
  }
  .versions li {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 9px 0;
  }
  .versions li + li { border-top: 1px solid var(--line); }
  .v-name {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .v-name strong { font-size: 0.92rem; overflow-wrap: anywhere; }
  .channel {
    margin-right: 6px;
    padding: 1px 6px;
    border-radius: 999px;
    background: var(--surface);
    font-size: 0.7rem;
    font-weight: 600;
  }
  /* Sits where the Install button would, so the column lines up. */
  .in-use { padding: 6px 12px; }
  .more { align-self: flex-start; }
  .game-link {
    align-self: flex-start;
    border: 0;
    background: none;
    padding: 0;
    color: var(--text);
    font: inherit;
    font-size: 1.05rem;
    font-weight: 600;
    text-align: left;
    cursor: pointer;
  }
  .game-link:hover, .game-link:focus-visible { color: var(--accent); text-decoration: underline; }
  .channel.latest { color: var(--accent); }

  .facts {
    display: flex;
    flex-direction: column;
    padding: 2px 12px;
    border-radius: 12px;
    background: var(--surface-2);
  }
  .facts div {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    padding: 9px 0;
    font-size: 0.85rem;
  }
  .facts div + div { border-top: 1px solid var(--line); }
  .linkish {
    border: 0;
    background: none;
    padding: 0;
    color: var(--accent);
    font: inherit;
    text-align: right;
    overflow-wrap: anywhere;
  }
  .vt.caution { color: #f5c542; }
  .vt.flagged { color: var(--danger); }


  @media (max-width: 600px) {
    .panel {
      --pad: 16px;
      inset: var(--safe-top, 0px) 0 0;
      /* Clear the phone's navigation bar, so the last section isn't under it. */
      padding-bottom: calc(var(--pad) + var(--safe-bottom, 0px));
      width: 100%;
      height: auto;
      max-height: none;
      border-radius: 0;
      border: 0;
    }
  }
</style>
