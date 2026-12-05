<script lang="ts">
  // Settings › Report a bug: a short form, a preview of exactly what goes to GitHub, then
  // either an issue filed with the player's GitHub account or GitHub's new-issue page in
  // the browser with the report on the clipboard and in a file.
  import { api, openUrl, type ReportFallback, type ReportPreview, type ReportSent } from "./api";
  import { platform } from "./platform.svelte";

  let title = $state("");
  let description = $state("");
  let steps = $state("");
  let includeLogs = $state(true);

  let preview = $state<ReportPreview | null>(null);
  let sent = $state<ReportSent | null>(null);
  let fallback = $state<ReportFallback | null>(null);
  let copied = $state(false);
  let busy = $state(false);
  let error = $state("");

  async function makePreview() {
    error = "";
    busy = true;
    try {
      preview = await api.bugReportPreview(title, description, steps, includeLogs);
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function send() {
    if (!preview) return;
    error = "";
    busy = true;
    try {
      sent = await api.bugReportSend(preview.title, preview.body);
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function copy(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
    } catch {
      copied = false;
    }
  }

  async function openInBrowser() {
    if (!preview) return;
    error = "";
    busy = true;
    try {
      // Copy first, while the click still counts as the player's action.
      await copy(preview.body);
      fallback = await api.bugReportFallback(preview.title, preview.body);
      await openUrl(fallback.url);
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  function reset() {
    title = description = steps = "";
    includeLogs = true;
    preview = sent = fallback = null;
    copied = false;
    error = "";
  }
</script>

{#if sent}
  <section>
    <h3>Thanks</h3>
    <p class="muted small">Your report is on GitHub as issue #{sent.number}. Replies show up there.</p>
    <div class="actions">
      <button class="btn ghost" onclick={reset}>Report something else</button>
      <button class="btn primary" onclick={() => sent && openUrl(sent.url)}>View on GitHub</button>
    </div>
  </section>
{:else if fallback && preview}
  <section>
    <h3>Finish on GitHub</h3>
    <p class="muted small">
      GitHub's new issue page opened in your browser with the report filled in, apart from the log.
      {copied ? "The full report is on your clipboard: paste it over the text there." : ""}
      It is also saved as <span class="file">{fallback.file}</span>, which you can drag into the issue.
    </p>
    <div class="actions">
      <button class="btn ghost" onclick={reset}>Done</button>
      {#if platform.info.os !== "android"}<button class="btn" onclick={() => api.openBugReportFolder()}>Show file</button>{/if}
      <button class="btn" onclick={() => preview && copy(preview.body)}>{copied ? "Copied" : "Copy report"}</button>
      <button class="btn primary" onclick={() => fallback && openUrl(fallback.url)}>Open GitHub again</button>
    </div>
  </section>
{:else if preview}
  <section>
    <h3>Check what will be sent</h3>
    <p class="muted small">
      This is exactly what goes to GitHub, where issues are public. Passwords, tokens, server addresses, user names
      and home folders were removed{preview.log_lines ? `; ${preview.log_lines} lines of log are included` : ""}.
    </p>
    <div class="row"><span>Title</span><span class="muted name">{preview.title}</span></div>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (focusable so keys and the right stick can scroll it) -->
    <pre class="body" tabindex="0" aria-label="Report text">{preview.body}</pre>
    {#if preview.login}
      <p class="muted small">Filed as <strong>{preview.login}</strong> on GitHub.</p>
    {:else}
      <p class="muted small">
        You're not signed in with GitHub, so the issue page opens in your browser with the report filled in. Signing in
        under Settings › GitHub lets Romora file it for you.
      </p>
    {/if}
    <div class="actions">
      <button class="btn ghost" onclick={() => (preview = null)} disabled={busy}>Edit</button>
      {#if preview.login}
        <button class="btn" onclick={openInBrowser} disabled={busy}>Use browser</button>
        <button class="btn primary" onclick={send} disabled={busy}>{busy ? "Sending…" : "Send to GitHub"}</button>
      {:else}
        <button class="btn primary" onclick={openInBrowser} disabled={busy}>Open on GitHub</button>
      {/if}
    </div>
  </section>
{:else}
  <section>
    <h3>Report a bug</h3>
    <p class="muted small">Tell us what went wrong. You'll see everything before it's sent.</p>
    <input class="field" placeholder="Short title, e.g. Saves don't sync after playing" maxlength="200" bind:value={title} aria-label="Title" />
    <textarea class="field" rows="5" placeholder="What happened, and what did you expect?" bind:value={description} aria-label="What happened"></textarea>
    <textarea class="field" rows="3" placeholder="Steps to make it happen again (optional)" bind:value={steps} aria-label="Steps to reproduce"></textarea>
    <button class="toggle" role="switch" aria-checked={includeLogs} onclick={() => (includeLogs = !includeLogs)}>
      <span>Include Romora's log<span class="muted sub">Recent activity and errors, with private details removed</span></span>
      <span class="knob" class:on={includeLogs}></span>
    </button>
    <div class="actions">
      <button class="btn primary" onclick={makePreview} disabled={busy || !title.trim() || !description.trim()}>
        {busy ? "Preparing…" : "Preview report"}
      </button>
    </div>
  </section>
{/if}
{#if error}<p class="error small">{error}</p>{/if}

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  h3 {
    margin: 0 0 6px;
    font-size: 0.8rem;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
  }
  textarea.field {
    font: inherit;
    color: inherit;
    resize: vertical;
    min-height: 3lh;
  }
  .small {
    font-size: 0.88rem;
    margin: 4px 0 0;
  }
  .sub {
    display: block;
    font-size: 0.78rem;
    font-weight: 400;
  }
  .row {
    display: flex;
    justify-content: space-between;
    gap: 16px;
    padding: 12px 14px;
    background: var(--surface);
    border-radius: 10px;
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .body {
    margin: 0;
    max-height: 340px;
    overflow: auto;
    padding: 12px 14px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 10px;
    font-size: 0.78rem;
    line-height: 1.45;
    white-space: pre-wrap;
    word-break: break-word;
  }
  .file {
    color: var(--text);
    word-break: break-all;
  }
  .toggle {
    display: flex;
    justify-content: space-between;
    align-items: center;
    width: 100%;
    border: 0;
    background: var(--surface);
    border-radius: 10px;
    padding: 12px 14px;
    text-align: left;
  }
  .knob {
    width: 38px;
    height: 22px;
    border-radius: 11px;
    background: var(--surface-2);
    position: relative;
    transition: background 0.15s;
    flex: none;
  }
  .knob::after {
    content: "";
    position: absolute;
    top: 3px;
    left: 3px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--muted);
    transition: transform 0.15s, background 0.15s;
  }
  .knob.on {
    background: var(--accent);
  }
  .knob.on::after {
    transform: translateX(16px);
    background: var(--accent-ink);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    justify-content: flex-end;
  }
</style>
