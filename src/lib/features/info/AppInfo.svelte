<script lang="ts">
  import MoreToggle from "$lib/ui/MoreToggle.svelte";
  import Loading from "$lib/ui/Loading.svelte";
  // The info window for a port or an emulator, laid out like a game's: a header that stays put
  // (back, name, favourite, install), then what it is, its versions and where it comes from.
  import { onMount } from "svelte";
  import { api, openUrl, pickFolder, type AppVersion, type Scan, type StoreItem, type Support } from "$lib/api/api";
  import { consoleName } from "$lib/utils/consoles";
  import { openPanel } from "$lib/state/gamepad.svelte";
  import { kindLabel, portGames, shortVersions } from "$lib/utils/ports";
  import { installApp, lib, loadApps, prepareGame, uninstallApp } from "$lib/state/state.svelte";
  import { isAndroid } from "$lib/platform/platform.svelte";
  import { downloadable, nav } from "$lib/state/catalog.svelte";
  import RemoveFromDevice from "$lib/components/RemoveFromDevice.svelte";
  import InfoPane from "./InfoPane.svelte";
  import { bannerUrls, snapUrls } from "$lib/state/coverUrls.svelte";

  let {
    item,
    canInstall = true,
    rail = false,
    onClose,
  }: { item: StoreItem; canInstall?: boolean; /** The Store's list sits beside it as a rail. */ rail?: boolean; onClose: () => void } = $props();

  const port = $derived(item.kind !== "emulator");
  // Never more than its Addons give: an entry Romora can't install here says why. Opening it
  // also reads a setup profile the project keeps in its own repository.
  let checkedSupport = $state<Support | null>(null);
  const support = $derived(checkedSupport ?? item.support);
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
  /** The full description, after "More". */
  let expanded = $state(false);
  let scan = $state<Scan | null>(null);
  let sha = $state<string | null>(null);
  let favourite = $state(false);
  /** Pictures from its project's README, asked for when it opens. */
  let readmeShots = $state<string[]>([]);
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
    downloadable(item.id).then((ok) => (hasFile = ok));
    refresh();
    if (item.support && (!item.support.configure || !item.support.saves || item.support.launch !== "direct")) api.appSupport(item.id).then((s) => (checkedSupport = s)).catch(() => {});
    api.resolveDownload(item.id).then((d) => ((scan = d.scan), (sha = d.sha256))).catch(() => {});
    api.appPictures(item.id).then((p) => (readmeShots = p)).catch(() => {});
    api.favouriteChoices().then((c) => (favourite = !!c[item.id]?.on)).catch(() => {});
    return openPanel({
      first: ["[data-primary]", ".info-pane .body button"],
      onAction: (a) => {
        if (a === "back") {
          onClose();
          return true;
        }
      },
    });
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

  /** Desktop: a copy the player installed themselves is used where it is, never moved or changed. */
  const canLink = !isAndroid();
  async function useOwnCopy() {
    error = "";
    try {
      const folder = await pickFolder(`Choose the folder ${item.name} is installed in`);
      if (!folder) return;
      busy = "link";
      await api.linkApp(item.id, folder);
      await loadApps();
    } catch (e) {
      error = String(e);
    } finally {
      busy = null;
    }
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
  /** A port's banner (its own pictures first, then its game's title screen), blurred behind the details. */
  const wallpapers = $derived.by(() => {
    if (!port) return [];
    const g = item.games[0];
    const own = (u: string | null | undefined) => (u && /^https:\/\//.test(u) ? [u] : []);
    return [...own(item.pictures?.hero), ...own(item.banner), ...(g ? bannerUrls(g.platform, g.title) : []), ...own(item.pictures?.cover), ...own(g?.cover)];
  });
  /** The slideshow: its sources' screenshots, its README's, then for a port its banner and its game's in-game picture and title screen. */
  const pictures = $derived.by(() => {
    const own = (u: string | null | undefined) => (u && /^https:\/\//.test(u) ? [[u]] : []);
    const g = port ? item.games[0] : undefined;
    return [
      ...(item.pictures?.screenshots ?? []).flatMap(own),
      ...readmeShots.flatMap(own),
      ...own(port ? item.pictures?.hero : null),
      ...(g ? [snapUrls(g.platform, g.title), bannerUrls(g.platform, g.title)] : []),
    ];
  });
  /** A port whose game the player doesn't have: it installs, but can't play anything yet. */
  const noGame = $derived(port && !mine.length);
  const installTitle = $derived(withGame && !withGame.downloaded ? `Get ${withGame.name} and ${item.name}` : `Install ${item.name}`);
</script>

<!-- The same window as a game's info (InfoPane), filled with what a port or emulator has. -->
<InfoPane title={item.name} backLabel="Back" {onClose} {rail} layer={rail ? 10 : 30} id={item.id} {wallpapers} {pictures}>
  {#snippet actions()}
    <button class="star" class:on={favourite} aria-label="Favourite" aria-pressed={favourite} title="Favourite: always ranked first for you" onclick={toggleFavourite}>{favourite ? "★" : "☆"}</button>
    {#if progress !== undefined}
      <span class="pct" role="status">{Math.round(progress * 100)}%</span>
    {:else if !app && installable}
      <button class="btn primary play-icon" class:danger={confirmAnyway} class:missing={noGame} data-primary onclick={install} aria-label={confirmAnyway ? "Install anyway" : installTitle} title={confirmAnyway ? "Flagged by VirusTotal: click again to install anyway" : installTitle}>
        <svg viewBox="0 0 24 24" aria-hidden="true" class="stroke"><path d="M12 4v11m0 0l-4.5-4.5M12 15l4.5-4.5M5 19h14" /></svg>
      </button>
    {/if}
  {/snippet}
  {#snippet meta()}
    {kindLabel(item)} · {consoles.map((c) => consoleName(c)).join(", ")}
    {#if port && item.games.length}
      · <button class="game-link" onclick={() => (nav.store = item.games[0])} title="Every port of {item.games[0].title}">{item.games[0].title}{item.games.length > 1 ? ` +${item.games.length - 1}` : ""}</button>
    {/if}
    {#if noGame}· <span class="no-game" title={item.requires ? `You need: ${item.requires}` : "It isn't in your library"}>You don't have this game</span>{/if}
  {/snippet}
  {#snippet status()}
    {#if hasFile === false && support?.install !== false}<p class="muted small">Its newest release has no file for this device yet.</p>{/if}
    {#if confirmAnyway}<p class="warn small">VirusTotal flags this file. Press install again to install it anyway.</p>{/if}
    {#if progress !== undefined}<div class="bar"><span style="width: {Math.round(progress * 100)}%"></span></div>{/if}
  {/snippet}
  {#snippet primary()}
    <section class="pane-section" aria-label="About">
      <h3 class="section-title">About<span class="section-tags">
    <div class="pane-tags">
      {#if app?.linked}<span class="pane-tag accent" title={app.path}>Your own copy</span>{:else if app}<span class="pane-tag accent">Installed · {app.version}</span>{/if}
    </div>
    {#if item.rating?.score}<span class="pane-tag accent" title="Players' rating{item.rating.count ? ` (${item.rating.count})` : ''}">★ {item.rating.score.toFixed(1)}</span>{/if}
      </span></h3>
      {#if item.description}
        <p class="pane-summary" class:clamped={!expanded}>{item.description}</p>
        {#if item.description.length > 260}<button class="pane-more" onclick={() => (expanded = !expanded)}>{expanded ? "Less" : "More"}</button>{/if}
      {:else}
        <p class="muted">No description from its source.</p>
      {/if}
      {#if item.requires && !port}<p class="muted small">You need: {item.requires}</p>{/if}
      {#if item.manual_steps?.length}
        <details class="small"><summary>Steps by hand after installing</summary><ol>{#each item.manual_steps as step (step)}<li>{step}</li>{/each}</ol></details>
      {/if}
      {#if !port && item.systems.length}
        <div class="pane-tags">{#each item.systems as s (s)}<span class="pane-tag">{consoleName(s)}</span>{/each}</div>
      {/if}
    </section>
    <section class="pane-section" aria-label="Versions">
      <h3 class="section-title">Versions</h3>
      {#if versions === null}
        <Loading />
      {:else}
        <ul class="pane-card versions">
          {#each allVersions ? versions : shortVersions(versions) as v (v.version)}
            <li class:current={v.current}>
              <div class="v-name">
                <span class="v-title"><strong>{v.version}</strong>{#if v.channel !== "stable"}<span class="channel">{v.channel === "nightly" ? "Nightly" : "Pre-release"}</span>{:else if v === versions[latestStable]}<span class="channel latest">Latest</span>{/if}</span>
                <span class="muted small">{[when(v.published), mb(v.size)].filter(Boolean).join(" · ")}</span>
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
        {#if shortVersions(versions).length < versions.length}
          <MoreToggle open={allVersions} hidden={versions.length - shortVersions(versions).length} onToggle={() => (allVersions = !allVersions)} />
        {/if}
      {/if}
      {#if app?.linked}
        <p class="muted small">Romora plays your own copy in {app.path}. It never moves or changes it; installing a version above switches to Romora's.</p>
      {:else if !app && canLink && progress === undefined}
        <button class="pane-more" disabled={busy !== null} onclick={useOwnCopy} title="Romora uses it where it is and finds its saves there">{busy === "link" ? "Checking…" : "Already installed it? Use your copy"}</button>
      {/if}
      {#if error}<p class="error small">{error}</p>{/if}
    </section>
  {/snippet}
  {#snippet aside()}
    {#if support}
      <!-- What Romora does with it: its own section, a line per thing, like a game's Activity. -->
      <section class="pane-section" aria-label="What Romora does with it">
        <h3 class="section-title">With Romora</h3>
        <ul class="pane-card support">
          {#each [
            { ok: support.install, text: support.install ? "Installs and updates here" : "Can't be installed here" },
            { ok: support.launch !== "no", text: support.launch === "direct" ? "Play starts the game" : support.launch === "program" ? "Play opens the program; pick your game there" : "Romora can't start it" },
            { ok: support.configure, text: support.configure ? "Set up for you" : "No setup from Romora" },
            { ok: support.saves, text: support.saves ? "Saves sync with RomM" : "Saves don't sync" },
          ] as line (line.text)}
            <li class:no={!line.ok}>
              <svg viewBox="0 0 24 24" aria-hidden="true">{#if line.ok}<path d="m4.5 12.5 5 5 10-11" />{:else}<path d="m6 6 12 12M18 6 6 18" />{/if}</svg>
              <span>{line.text}</span>
            </li>
          {/each}
        </ul>
        {#each support.notes as note (note)}<p class="muted small">{note}</p>{/each}
      </section>
    {/if}
    <section class="pane-section" aria-label="Source">
    <h3 class="section-title">Source</h3>
    <dl class="pane-card">
      {#if scan}
        <div>
          <dt>Safety</dt>
          <dd>{#if scan.link}<button class="linkish vt {scan.status}" onclick={() => openUrl(scan!.link!)}>{scanLine(scan)}</button>{:else}<span class="vt {scan.status}">{scanLine(scan)}</span>{/if}</dd>
        </div>
      {/if}
      {#if item.ai}<div><dt>Made with AI</dt><dd title="Its source says so">{item.ai === "generated" ? "Mostly (AI-generated)" : "Partly (AI-assisted)"}</dd></div>{/if}
      {#if item.sources?.length}<div><dt>Listed by</dt><dd>{item.sources.map((x) => x.addon_name).join(", ")}</dd></div>{/if}
      {#if item.rating?.score}<div><dt>Players' rating</dt><dd>★ {item.rating.score.toFixed(1)}{item.rating.count ? ` (${item.rating.count})` : ""}</dd></div>{/if}
      {#if repoLink}<div><dt>Repository</dt><dd><button class="linkish" onclick={() => openUrl(repoLink!.url)}>{repoLink.label}</button></dd></div>{/if}
      {#if links.length}
        <div><dt>{links.length === 1 ? "Link" : "Links"}</dt><dd class="link-list">{#each links as l (l.url)}<button class="linkish" onclick={() => openUrl(l.url)}>{l.label}</button>{/each}</dd></div>
      {/if}
    </dl>
    </section>
    {#if app}
      {#if app.linked}
        <RemoveFromDevice name={item.name} verb="Forget" busyText="Forgetting…" question="Stop using your copy?" note="Its folder and files stay." busy={lib.removing[item.id]} onRemove={() => uninstallApp(item.id, item.name)} />
      {:else}
        <RemoveFromDevice name={item.name} note="Your games and saves stay." busy={lib.removing[item.id]} onRemove={() => uninstallApp(item.id, item.name)} />
      {/if}
    {/if}
  {/snippet}
</InfoPane>

<style>
  /* Only what a port or emulator adds; the window itself is InfoPane's. */
  /* Favourite and install sit together on the right, where a game's Play is. */
  .star { margin-left: auto; }
  .star + .play-icon, .star + .pct { margin-left: 0; }
  .pct { font-weight: 600; font-variant-numeric: tabular-nums; }
  .play-icon.missing { background: var(--star); border-color: var(--star); color: #1a1400; }
  .no-game { color: var(--star); font-weight: 600; }
  .play-icon.danger { background: var(--danger); border-color: var(--danger); }
  .game-link { border: 0; background: none; padding: 0; color: var(--text); font: inherit; font-weight: 600; cursor: pointer; }
  .game-link:hover, .game-link:focus-visible { color: var(--accent); text-decoration: underline; }
  .warn { margin: 0; color: var(--danger); }
  .bar { height: 4px; border-radius: 999px; background: var(--line); overflow: hidden; }
  .bar span { display: block; height: 100%; background: var(--accent); transition: width 0.3s; }
  .support li { justify-content: flex-start; align-items: center; gap: 10px; font-size: var(--font-body-sm); padding: 10px 0; }
  .support svg { flex: none; width: 18px; height: 18px; fill: none; stroke: var(--accent); stroke-width: 2.6; stroke-linecap: round; stroke-linejoin: round; }
  .support li span { flex: 1; }
  .support li.no { color: var(--muted); }
  .support li.no svg { stroke: var(--danger); }
  .ok { color: var(--accent); font-weight: 600; font-size: var(--font-small); }
  .link-list { display: flex; flex-direction: column; align-items: flex-end; gap: 4px; }
  dd .linkish { text-align: right; }
  .vt.caution { color: var(--star); }
  .vt.flagged { color: var(--danger); }
  .versions li { align-items: center; justify-content: flex-start; gap: 8px; }
  .v-name { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .v-name strong { font-size: var(--font-body-sm); overflow-wrap: anywhere; }
  .v-title { display: flex; align-items: center; gap: 8px; min-width: 0; }
  .channel { flex: none; padding: 1px 7px; border-radius: 999px; background: var(--surface); font-size: var(--font-2xs); font-weight: 600; }
  .channel.latest { color: var(--accent); }
  /* Every row's action the same size and in the same place. */
  .compact-btn, .in-use { min-width: 78px; padding: 6px 12px; font-size: var(--font-small); justify-content: center; text-align: center; }
  .versions li > .compact-btn + .compact-btn { margin-left: -2px; }
</style>
