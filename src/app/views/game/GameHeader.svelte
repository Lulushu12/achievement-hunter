<script lang="ts">
  import { save } from "@tauri-apps/plugin-dialog";
  import { api } from "$lib/api";
  import { attempt, gameMenuItems } from "$lib/gameActions";
  import { errMsg, fmtPlaytime, pct, relTime, runnerLabel } from "$lib/format";
  import { live } from "$lib/stores/live.svelte";
  import { go } from "$lib/stores/router.svelte";
  import { settings } from "$lib/stores/settings.svelte";
  import { menuFromButton, notify } from "$lib/stores/ui.svelte";
  import type { GameDetail } from "$lib/types";
  import Cover from "../../components/Cover.svelte";
  import Icon from "../../components/Icon.svelte";
  import Modal from "../../components/Modal.svelte";
  import PlatformBadge from "../../components/PlatformBadge.svelte";
  import ProgressRing from "../../components/ProgressRing.svelte";
  import CollectionModal from "../library/CollectionModal.svelte";

  let { detail }: { detail: GameDetail } = $props();

  const game = $derived(detail.game);
  const primary = $derived(detail.sets.find((s) => s.set.isPrimary) ?? detail.sets[0] ?? null);
  const stats = $derived.by(() => {
    const list = primary?.achievements ?? [];
    let unlocked = 0;
    let pts = 0;
    let ptsTotal = 0;
    for (const a of list) {
      ptsTotal += a.points ?? 0;
      if (a.unlockedAt) {
        unlocked++;
        pts += a.points ?? 0;
      }
    }
    return { unlocked, total: list.length, pts, ptsTotal };
  });
  const platforms = $derived([...new Set(detail.sets.map((s) => s.set.platform))]);
  const playing = $derived(live.isPlaying(game.id));

  let exportOpen = $state(false);
  let includeRules = $state(true);
  let newCollection = $state(false);

  async function exportPack() {
    try {
      const path = await save({
        defaultPath: `${game.name.replace(/[^\w\- ]+/g, "").trim() || "game"}.ahpack.json`,
        filters: [{ name: "Achievement pack", extensions: ["json"] }],
      });
      if (!path) return;
      if (await attempt("Export failed", api.exportPack(game.id, path, includeRules))) {
        notify.ok("Pack exported", path);
        exportOpen = false;
      }
    } catch (e) {
      notify.error("Export failed", errMsg(e));
    }
  }

  function menu(e: MouseEvent) {
    menuFromButton(e, [
      ...gameMenuItems(game, detail.collections, { open: false, onNewCollection: () => (newCollection = true) }),
      { separator: true },
      { label: "Export achievement pack…", icon: "upload", onclick: () => (exportOpen = true) },
    ]);
  }
</script>

<header class="hero">
  <div class="backdrop" aria-hidden="true">
    <Cover src={game.cover} name={game.name} class="bd" />
  </div>
  <div class="inner">
    <a class="back" href="#/library"><Icon name="chevron-left" size={16} />Library</a>
    <div class="main">
      <Cover src={game.cover} name={game.name} class="art" />
      <div class="info">
        <div class="row wrap tags">
          {#if playing}<span class="badge success"><span class="dot"></span>Now playing</span>{/if}
          {#each platforms as p (p)}<PlatformBadge id={p} long />{/each}
          {#if game.runner}<span class="badge">{runnerLabel(game.runner)}</span>{/if}
          {#if game.hidden}<span class="badge warn"><Icon name="eye-off" size={11} />Hidden</span>{/if}
          {#each detail.collections as cid (cid)}
            {@const c = live.collection(cid)}
            {#if c}<span class="badge"><span class="cdot" style:background={c.color}></span>{c.name}</span>{/if}
          {/each}
        </div>
        <h1 class="title">{game.name}</h1>
        <div class="stats">
          <div class="stat">
            <span class="k">Achievements</span>
            <span class="v">{stats.unlocked}<span class="faint">/{stats.total}</span></span>
          </div>
          {#if settings.value.ui.showPoints && stats.ptsTotal > 0}
            <div class="stat">
              <span class="k">Points</span>
              <span class="v">{stats.pts}<span class="faint">/{stats.ptsTotal}</span></span>
            </div>
          {/if}
          <div class="stat">
            <span class="k">Playtime</span>
            <span class="v">{fmtPlaytime(game.playtimeSec)}</span>
          </div>
          <div class="stat">
            <span class="k">Last played</span>
            <span class="v sm">{game.lastPlayedAt ? relTime(game.lastPlayedAt) : "Never"}</span>
          </div>
        </div>
        {#if game.installPath || game.prefixPath}
          <div class="paths">
            {#if game.installPath}<span class="mono ellipsis" title={game.installPath}><Icon name="folder" size={12} /> {game.installPath}</span>{/if}
            {#if game.prefixPath}<span class="mono ellipsis" title={game.prefixPath}><Icon name="layers" size={12} /> {game.prefixPath}</span>{/if}
          </div>
        {/if}
      </div>
      <div class="side">
        <ProgressRing value={pct(stats.unlocked, stats.total)} size={92} stroke={7}>
          <div class="ring-lbl">
            <b>{pct(stats.unlocked, stats.total)}%</b>
            <span class="faint tiny">{primary ? "complete" : "no list"}</span>
          </div>
        </ProgressRing>
        <div class="row actions">
          <button
            class="btn icon"
            class:fav={game.favorite}
            aria-pressed={game.favorite}
            aria-label={game.favorite ? "Remove from favorites" : "Add to favorites"}
            title="Favorite"
            onclick={() => attempt("Couldn't update favorite", api.updateGame(game.id, { favorite: !game.favorite }))}
          >
            <Icon name={game.favorite ? "star-fill" : "star"} />
          </button>
          <button class="btn" onclick={() => go("/add", { q: game.name, attach: game.id })}>
            <Icon name="search" size={15} />Find lists
          </button>
          <button class="btn icon" onclick={menu} aria-label="More actions"><Icon name="more" /></button>
        </div>
      </div>
    </div>
  </div>
</header>

{#if exportOpen}
  <Modal title="Export achievement pack" size="sm" onclose={() => (exportOpen = false)}>
    <div class="stack">
      <p class="muted small">
        Saves every achievement list of <b>{game.name}</b> (names, descriptions, icons, rarity) into one file you can
        share or re-import later. Unlock progress is not included.
      </p>
      <label class="row small">
        <input type="checkbox" bind:checked={includeRules} />
        Include this game's detection rules
      </label>
    </div>
    {#snippet footer()}
      <button class="btn ghost" onclick={() => (exportOpen = false)}>Cancel</button>
      <button class="btn primary" onclick={exportPack}><Icon name="upload" size={15} />Choose file & export</button>
    {/snippet}
  </Modal>
{/if}

{#if newCollection}
  <CollectionModal addGameId={game.id} onclose={() => (newCollection = false)} />
{/if}

<style>
  .hero {
    position: relative;
    overflow: hidden;
    border-bottom: 1px solid var(--border);
  }
  .backdrop {
    position: absolute;
    inset: -40px;
    opacity: 0.35;
    filter: blur(40px) saturate(1.4);
    pointer-events: none;
  }
  .backdrop :global(.bd) {
    width: 100%;
    height: 100%;
  }
  .hero::after {
    content: "";
    position: absolute;
    inset: 0;
    background: linear-gradient(180deg, transparent 0%, var(--bg) 100%);
    pointer-events: none;
  }
  .inner {
    position: relative;
    z-index: 1;
    max-width: 1500px;
    margin: 0 auto;
    padding: 1rem calc(var(--pad) * 2) 1.4rem;
  }
  .back {
    display: inline-flex;
    align-items: center;
    gap: 0.2rem;
    color: var(--text-dim);
    font-size: 0.85rem;
    margin-bottom: 0.8rem;
  }
  .main {
    display: flex;
    gap: 1.4rem;
    align-items: flex-end;
  }
  .main > :global(.art) {
    width: 132px;
    aspect-ratio: 2 / 3;
    border-radius: var(--r);
    box-shadow: var(--shadow);
    flex: none;
  }
  .info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
  }
  .tags {
    gap: 0.35rem;
  }
  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: currentColor;
  }
  .cdot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
  }
  .title {
    font-size: 2rem;
    line-height: 1.1;
    word-break: break-word;
  }
  .stats {
    display: flex;
    gap: 1.8rem;
    flex-wrap: wrap;
  }
  .stat {
    display: flex;
    flex-direction: column;
  }
  .k {
    font-size: 0.7rem;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--text-faint);
    font-weight: 650;
  }
  .v {
    font-size: 1.15rem;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }
  .v.sm {
    font-size: 0.95rem;
    padding-top: 0.2rem;
  }
  .paths {
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
    color: var(--text-faint);
    max-width: 44rem;
  }
  .side {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 0.8rem;
  }
  .ring-lbl {
    display: flex;
    flex-direction: column;
    align-items: center;
    line-height: 1.1;
  }
  .ring-lbl b {
    font-size: 1.2rem;
  }
  .actions {
    gap: 0.4rem;
  }
  .fav {
    color: var(--gold);
  }
  @media (max-width: 980px) {
    .main {
      flex-wrap: wrap;
    }
    .side {
      flex-direction: row;
      align-items: center;
      width: 100%;
    }
  }
</style>
