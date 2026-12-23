<script lang="ts">
  import MoreToggle from "$lib/ui/MoreToggle.svelte";
  import Icon from "$lib/ui/Icon.svelte";
  import Loading from "$lib/ui/Loading.svelte";
  // The info window for a port or an emulator, laid out like a game's: a header that stays put
  // (back, name, favourite, install), then what it is, its versions and where it comes from.
  import { onMount } from "svelte";
  import { api, openUrl, pickFolder, type AppVersion, type StoreItem, type Support } from "$lib/api/api";
  import { consoleName } from "$lib/utils/consoles";
  import { kindLabel, portGames, shortVersions } from "$lib/utils/ports";
  import { updateApp, updateFor, updating } from "$lib/state/appUpdates.svelte";
  import { installApp, prepareGame } from "$lib/state/installs.svelte";
  import { uninstallApp } from "$lib/state/removal.svelte";
  import { lib, loadApps } from "$lib/state/state.svelte";
  import { isAndroid } from "$lib/platform/platform.svelte";
  import { downloadable, nav } from "$lib/state/catalog.svelte";
  import RemoveFromDevice from "$lib/components/RemoveFromDevice.svelte";
  import AppVersions from "./AppVersions.svelte";
  import InfoPane from "./InfoPane.svelte";
  import Summary from "./Summary.svelte";
  import { bannerUrls, snapUrls } from "$lib/state/coverUrls.svelte";
  import { formatBytes, formatDate } from "$lib/utils/format";
  import ProgressBar from "$lib/ui/ProgressBar.svelte";
  import Badge from "$lib/ui/Badge.svelte";
  import FavouriteButton from "$lib/components/FavouriteButton.svelte";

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
  const update = $derived(updateFor(item.id));
  const progress = $derived(lib.progress[`app:${item.id}`]);
  const consoles = $derived(port ? [...new Set(item.games.map((g) => g.platform))] : item.systems);

  /** The full description, after "More". */
  let favourite = $state(false);
  /** Pictures from its project's README, asked for when it opens. */
  let readmeShots = $state<string[]>([]);
  let error = $state("");

  /** The player's copies of the games this port plays: with one, a single press gets the game
   * and the port together and sets them up. */
  const mine = $derived(portGames(item, lib.games));
  const withGame = $derived(mine.find((g) => !g.downloaded) ?? mine[0]);

  onMount(() => {
    downloadable(item.id).then((ok) => (hasFile = ok));
    if (item.support && (!item.support.configure || !item.support.saves || item.support.launch !== "direct")) api.appSupport(item.id).then((s) => (checkedSupport = s)).catch(() => {});
    api.appPictures(item.id).then((p) => (readmeShots = p)).catch(() => {});
    api.favouriteChoices().then((c) => (favourite = !!c[item.id]?.on)).catch(() => {});
  });
  async function install() {
    // With the game in the player's library, both come together and are set up.
    if (withGame) await prepareGame(withGame, item.id, item.name);
    else await installApp(item.id, item.name);
  }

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
<InfoPane title={item.name} backLabel="Back" {onClose} {rail} level={rail ? 10 : 30} id={item.id} {wallpapers} {pictures}>
  {#snippet actions()}
    <span class="fav"><FavouriteButton id={item.id} bind:on={favourite} onError={(e) => (error = e)} /></span>
    {#if progress !== undefined}
      <span class="pct" role="status">{Math.round(progress * 100)}%</span>
    {:else if !app && installable}
      <button class="btn primary play-icon" class:missing={noGame} data-primary onclick={install} aria-label={installTitle} title={installTitle}>
        <Icon name="download" size="22px" weight={2.4} />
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
    {#if update && !updating(item.id)}<div><button class="btn primary compact-btn" data-primary onclick={() => updateApp(update)}>Update to {update.latest}</button></div>{/if}
    {#if hasFile === false && support?.install !== false}<p class="muted small">Its newest release has no file for this device yet.</p>{/if}
    {#if progress !== undefined}<ProgressBar value={progress} />{/if}
    {#if error}<p class="error small">{error}</p>{/if}
  {/snippet}
  {#snippet primary()}
    <section class="pane-section" aria-label="About">
      <h3 class="section-title">About<span class="section-tags">
    <div class="pane-tags">
      {#if app?.linked}<Badge tone="accent" title={app.path}>Your own copy</Badge>{:else if app}<Badge tone="accent">Installed · {app.version}</Badge>{/if}
    </div>
    {#if item.rating?.score}<Badge tone="accent" title="Players' rating{item.rating.count ? ` (${item.rating.count})` : ''}">★ {item.rating.score.toFixed(1)}</Badge>{/if}
      </span></h3>
      {#if item.description}
        <Summary text={item.description} />
      {:else}
        <p class="muted">No description from its source.</p>
      {/if}
      {#if item.requires && !port}<p class="muted small">You need: {item.requires}</p>{/if}
      {#if item.manual_steps?.length}
        <details class="small"><summary>Steps by hand after installing</summary><ol>{#each item.manual_steps as step (step)}<li>{step}</li>{/each}</ol></details>
      {/if}
      {#if !port && item.systems.length}
        <div class="pane-tags">{#each item.systems as s (s)}<Badge>{consoleName(s)}</Badge>{/each}</div>
      {/if}
    </section>
    <AppVersions {item} {installable} />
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
              <span class="mark"><Icon name={line.ok ? "check" : "close"} weight={2.6} /></span>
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
  .fav { margin-left: auto; }
  .fav + .play-icon, .fav + .pct { margin-left: 0; }
  .pct { font-weight: 600; font-variant-numeric: tabular-nums; }
  .play-icon.missing { background: var(--star); border-color: var(--star); color: var(--scrim); }
  .no-game { color: var(--star); font-weight: 600; }
  .game-link { border: 0; background: none; padding: 0; color: var(--text); font: inherit; font-weight: 600; cursor: pointer; }
  .game-link:hover, .game-link:focus-visible { color: var(--accent); text-decoration: underline; }
  .support li { justify-content: flex-start; align-items: center; gap: 10px; font-size: var(--font-body-sm); padding: 10px 0; }
  .support .mark { color: var(--accent); }
  .support li > :last-child { flex: 1; }
  .support li.no { color: var(--muted); }
  .support li.no .mark { color: var(--danger); }
  .link-list { display: flex; flex-direction: column; align-items: flex-end; gap: 4px; }
  dd .linkish { text-align: right; }
</style>
