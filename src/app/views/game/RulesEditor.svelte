<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "$lib/api";
  import { errMsg } from "$lib/format";
  import { settings } from "$lib/stores/settings.svelte";
  import { confirmDialog, notify } from "$lib/stores/ui.svelte";
  import type { Game, RuleTestResult } from "$lib/types";
  import ErrorBox from "../../components/ErrorBox.svelte";
  import Icon from "../../components/Icon.svelte";

  let { game }: { game: Game } = $props();

  let text = $state("");
  let saved = $state<string | null>(null);
  let loading = $state(true);
  let loadError = $state<string | null>(null);
  let saveError = $state<string | null>(null);
  let busy = $state<"" | "save" | "test" | "template">("");
  let results = $state<RuleTestResult[] | null>(null);
  let testError = $state<string | null>(null);

  const dirty = $derived(text !== (saved ?? ""));
  const lines = $derived(Math.max(18, text.split("\n").length + 2));

  async function load() {
    loading = true;
    try {
      saved = await api.getRules(game.id);
      text = saved ?? "";
      loadError = null;
    } catch (e) {
      loadError = errMsg(e);
    }
    loading = false;
  }

  onMount(load);

  async function insertTemplate() {
    if (text.trim()) {
      const ok = await confirmDialog({
        title: "Replace current rules?",
        message: "The editor content will be replaced with a fresh template for this game. Unsaved edits are lost.",
        confirmLabel: "Replace",
      });
      if (!ok) return;
    }
    busy = "template";
    try {
      text = await api.rulesTemplate(game.id);
    } catch (e) {
      notify.error("Couldn't build a template", errMsg(e));
    }
    busy = "";
  }

  async function save() {
    busy = "save";
    try {
      await api.saveRules(game.id, text);
      saved = text;
      saveError = null;
      notify.ok("Rules saved", "Detection reloaded with the new rules.");
    } catch (e) {
      saveError = errMsg(e);
    }
    busy = "";
  }

  async function test() {
    busy = "test";
    try {
      results = await api.testRules(game.id);
      testError = null;
    } catch (e) {
      testError = errMsg(e);
      results = null;
    }
    busy = "";
  }

  function onkeydown(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key === "s") {
      e.preventDefault();
      save();
    } else if (e.key === "Tab" && !e.shiftKey) {
      e.preventDefault();
      const el = e.currentTarget as HTMLTextAreaElement;
      const { selectionStart: s, selectionEnd: end } = el;
      text = text.slice(0, s) + "  " + text.slice(end);
      requestAnimationFrame(() => el.setSelectionRange(s + 2, s + 2));
    }
  }

  const matched = $derived(results?.filter((r) => r.matched).length ?? 0);
</script>

<div class="stack">
  <div class="info-box">
    <Icon name="info" size={16} />
    <div>
      Detection rules unlock achievements for games without Steam data — e.g. by watching a save file, a log line or
      a registry value inside the Wine prefix. Start from <b>Insert template</b>, then <b>Validate &amp; save</b>
      (the backend checks the syntax) and <b>Test rules</b> to see what would match right now.
      {#if !settings.value.detection.rules}
        <br /><span class="warn-txt">Rule detection is currently turned off in Settings → Detection.</span>
      {/if}
    </div>
  </div>

  <ErrorBox error={loadError} onretry={load} />

  <div class="toolbar">
    <button class="btn" onclick={insertTemplate} disabled={!!busy || loading}>
      <Icon name="sparkle" size={15} />Insert template
    </button>
    <span class="spacer"></span>
    {#if dirty}<span class="faint small">Unsaved changes</span>{/if}
    <button class="btn ghost" onclick={() => (text = saved ?? "")} disabled={!dirty || !!busy}>Revert</button>
    <button class="btn" onclick={test} disabled={!!busy || loading}>
      <Icon name="play" size={14} class={busy === "test" ? "spin" : ""} />Test rules
    </button>
    <button class="btn primary" onclick={save} disabled={!!busy || loading}>
      <Icon name="check" size={15} />Validate &amp; save
    </button>
  </div>

  {#if saveError}
    <div class="error-box" role="alert">
      <Icon name="alert" />
      <div class="grow">
        <b>The rules were not saved:</b>
        <pre>{saveError}</pre>
      </div>
      <button class="btn ghost icon sm" onclick={() => (saveError = null)} aria-label="Dismiss"><Icon name="x" size={14} /></button>
    </div>
  {/if}

  {#if loading}
    <div class="skeleton" style="height: 320px"></div>
  {:else}
    <div class="editor">
      <div class="gutter" aria-hidden="true">
        {#each Array(lines) as _, i (i)}<div>{i + 1}</div>{/each}
      </div>
      <textarea
        class="code-area"
        bind:value={text}
        rows={lines}
        spellcheck="false"
        autocomplete="off"
        aria-label="Detection rules for {game.name}"
        placeholder="No rules yet — click “Insert template” to start."
        {onkeydown}
      ></textarea>
    </div>
    <div class="faint tiny"><span class="kbd">Ctrl</span> + <span class="kbd">S</span> validates &amp; saves · <span class="kbd">Tab</span> indents</div>
  {/if}

  {#if testError}
    <ErrorBox error={"Test failed: " + testError} />
  {/if}

  {#if results}
    <div class="card">
      <div class="card-title">
        <Icon name="play" size={15} />Test results
        <span class="spacer"></span>
        <span class="badge {matched ? 'success' : ''}">{matched} of {results.length} would unlock</span>
      </div>
      {#if results.length === 0}
        <p class="faint small">No rules were evaluated. Save some rules first.</p>
      {:else}
        <table class="table">
          <thead><tr><th>Achievement</th><th>Result</th><th>Detail</th></tr></thead>
          <tbody>
            {#each results as r (r.achievementId)}
              <tr>
                <td class="mono">{r.achievementId}</td>
                <td>
                  {#if r.matched}<span class="badge success"><Icon name="check" size={11} />Matched</span>
                  {:else}<span class="badge">Not matched</span>{/if}
                </td>
                <td class="small muted detail">{r.detail}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      {/if}
    </div>
  {/if}
</div>

<style>
  .warn-txt {
    color: var(--warn);
  }
  pre {
    margin: 0.3rem 0 0;
    font-family: var(--mono);
    font-size: 0.8rem;
    white-space: pre-wrap;
  }
  .editor {
    display: flex;
    border: 1px solid var(--border-strong);
    border-radius: var(--r);
    background: var(--bg-elev);
    overflow: auto;
    max-height: 65vh;
  }
  .editor:focus-within {
    border-color: var(--accent);
    box-shadow: 0 0 0 3px var(--accent-soft);
  }
  .gutter {
    padding: 0.7rem 0.5rem 0.7rem 0.7rem;
    text-align: right;
    color: var(--text-faint);
    font-family: var(--mono);
    font-size: 0.8rem;
    line-height: 1.55;
    user-select: none;
    border-right: 1px solid var(--border);
    background: var(--surface);
    position: sticky;
    left: 0;
  }
  .code-area {
    flex: 1;
    border: 0;
    outline: none;
    resize: none;
    background: transparent;
    color: var(--text);
    font-family: var(--mono);
    font-size: 0.8rem;
    line-height: 1.55;
    padding: 0.7rem 0.8rem;
    white-space: pre;
    overflow: hidden;
    tab-size: 2;
    min-width: 0;
  }
  .detail {
    white-space: pre-wrap;
  }
</style>
