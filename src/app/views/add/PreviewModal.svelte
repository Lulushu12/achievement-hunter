<script lang="ts">
  import { untrack } from "svelte";
  import { api, img } from "$lib/api";
  import { errMsg, fmtPct, sourceLabel, tierColor, tierFor } from "$lib/format";
  import { live } from "$lib/stores/live.svelte";
  import { go } from "$lib/stores/router.svelte";
  import { settings } from "$lib/stores/settings.svelte";
  import { notify } from "$lib/stores/ui.svelte";
  import type { FetchedSet, SearchResult } from "$lib/types";
  import AchIcon from "../../components/AchIcon.svelte";
  import ErrorBox from "../../components/ErrorBox.svelte";
  import GamePicker from "../../components/GamePicker.svelte";
  import Icon from "../../components/Icon.svelte";
  import Modal from "../../components/Modal.svelte";
  import PlatformBadge from "../../components/PlatformBadge.svelte";

  let {
    result,
    attachTo = null,
    onclose,
  }: { result: SearchResult; attachTo?: string | null; onclose: () => void } = $props();

  let data = $state<FetchedSet | null>(null);
  let error = $state<string | null>(null);
  let loading = $state(true);
  let busy = $state(false);
  // svelte-ignore state_referenced_locally
  let mode = $state<"new" | "attach">(attachTo ? "attach" : "new");
  // svelte-ignore state_referenced_locally
  let target = $state<string | null>(attachTo);

  const theme = $derived(settings.value.notification);

  async function load() {
    loading = true;
    try {
      data = await api.previewList(result.source, result.sourceRef);
      error = null;
    } catch (e) {
      error = errMsg(e);
    }
    loading = false;
  }

  $effect(() => {
    void result;
    untrack(load);
  });

  const totals = $derived.by(() => {
    const list = data?.achievements ?? [];
    return {
      points: list.reduce((s, a) => s + (a.points ?? 0), 0),
      secret: list.filter((a) => a.hidden).length,
    };
  });

  const suggested = $derived.by(() => {
    const n = (data?.gameName ?? result.title).toLowerCase();
    return live.games.find((g) => g.name.toLowerCase() === n) ?? null;
  });

  async function add() {
    if (mode === "attach" && !target) return;
    busy = true;
    try {
      const gid = await api.attachList(mode === "attach" ? target : null, result.source, result.sourceRef);
      notify.ok(mode === "attach" ? "List attached" : "Game added", data?.gameName ?? result.title);
      live.refreshGames();
      onclose();
      go("/game/" + encodeURIComponent(gid));
    } catch (e) {
      notify.error("Couldn't add the list", errMsg(e));
    }
    busy = false;
  }
</script>

<Modal title={data?.gameName ?? result.title} subtitle="{sourceLabel(result.source)} · {data?.name ?? result.platform}" size="lg" {onclose}>
  {#snippet header()}
    <PlatformBadge id={data?.platform ?? result.platform} long />
  {/snippet}
  {#if loading}
    <div class="stack">
      {#each Array(6) as _, i (i)}
        <div class="row"><div class="skeleton" style="width: 44px; height: 44px"></div><div class="skeleton grow" style="height: 2.2rem"></div></div>
      {/each}
    </div>
  {:else if error}
    <ErrorBox {error} onretry={load} />
  {:else if data}
    <div class="summary">
      {#if data.coverUrl}<img class="cov" src={img(data.coverUrl)} alt="" />{/if}
      <div class="stack0">
        <b>{data.achievements.length} achievements</b>
        <span class="muted small">
          {#if totals.points}{totals.points} points · {/if}{totals.secret} secret · {data.name}
        </span>
        {#if suggested && !attachTo}
          <span class="small hint"><Icon name="info" size={13} /> You already have <b>{suggested.name}</b> in your library —
            <button class="linkish" onclick={() => { mode = "attach"; target = suggested.id; }}>attach to it</button>?</span>
        {/if}
      </div>
    </div>
    {#if data.achievements.length === 0}
      <p class="muted">This list has no achievements.</p>
    {:else}
      <ul class="list">
        {#each data.achievements as a (a.id)}
          <li>
            <AchIcon icon={a.iconUrl} size={40} />
            <div class="grow" class:spoiler={a.hidden && !settings.value.ui.revealHidden} title={a.hidden ? "Secret — hover to reveal" : undefined}>
              <div class="nm"><span class="txt">{a.name}</span>{#if a.hidden}<span class="badge sec"><Icon name="eye-off" size={10} />Secret</span>{/if}</div>
              <div class="muted small txt">{a.description}</div>
            </div>
            {#if a.rarityPct != null}
              <span class="rar" style:color={tierColor(tierFor(a.rarityPct, theme), theme)}>{fmtPct(a.rarityPct)}</span>
            {/if}
            {#if a.points != null}<span class="pts">{a.points}<small>G</small></span>{/if}
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
  {#snippet footer()}
    <div class="segmented" role="group" aria-label="Add mode">
      <button aria-pressed={mode === "new"} onclick={() => (mode = "new")}>New game</button>
      <button aria-pressed={mode === "attach"} onclick={() => (mode = "attach")} disabled={live.games.length === 0}>Attach to existing</button>
    </div>
    {#if mode === "attach"}
      <div class="picker"><GamePicker bind:value={target} label="Game to attach to" up /></div>
    {/if}
    <span class="spacer"></span>
    <button class="btn ghost" onclick={onclose}>Cancel</button>
    <button class="btn primary" onclick={add} disabled={busy || loading || !!error || (mode === "attach" && !target)}>
      <Icon name={mode === "attach" ? "link" : "plus"} size={15} />
      {mode === "attach" ? "Attach list" : "Add as new game"}
    </button>
  {/snippet}
</Modal>

<style>
  .summary {
    display: flex;
    gap: 0.9rem;
    align-items: center;
    padding-bottom: 0.8rem;
    margin-bottom: 0.3rem;
    border-bottom: 1px solid var(--border);
  }
  .cov {
    width: 120px;
    max-height: 90px;
    object-fit: cover;
    border-radius: var(--r-sm);
  }
  .stack0 {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
  }
  .hint {
    color: var(--text-dim);
  }
  .linkish {
    border: 0;
    background: none;
    padding: 0;
    color: var(--accent-strong);
    font: inherit;
    cursor: pointer;
    text-decoration: underline;
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  li {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    padding: 0.5rem 0.2rem;
    border-bottom: 1px solid var(--border);
  }
  li:last-child {
    border-bottom: 0;
  }
  .nm {
    font-weight: 600;
    font-size: 0.9rem;
    display: flex;
    gap: 0.4rem;
    align-items: center;
  }
  .sec {
    font-size: 0.62rem;
  }
  .spoiler .txt {
    filter: blur(5px);
    transition: filter 0.2s;
  }
  .spoiler:hover .txt {
    filter: none;
  }
  .rar {
    font-size: 0.8rem;
    font-weight: 650;
    min-width: 3rem;
    text-align: right;
  }
  .pts {
    font-weight: 700;
    min-width: 2.4rem;
    text-align: right;
  }
  .pts small {
    color: var(--text-faint);
    font-size: 0.7rem;
  }
  .picker {
    min-width: 16rem;
    flex: 1;
    max-width: 22rem;
  }
</style>
