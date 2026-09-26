<script lang="ts">
  import { fmtPlaytime, pct, relTime, runnerLabel } from "$lib/format";
  import { live } from "$lib/stores/live.svelte";
  import { gameHref, go } from "$lib/stores/router.svelte";
  import { settings } from "$lib/stores/settings.svelte";
  import type { GameSummary, Settings } from "$lib/types";
  import Cover from "../../components/Cover.svelte";
  import Icon from "../../components/Icon.svelte";
  import PlatformBadge from "../../components/PlatformBadge.svelte";
  import ProgressBar from "../../components/ProgressBar.svelte";

  let {
    games,
    oncontextmenu,
    onfavorite,
  }: {
    games: GameSummary[];
    oncontextmenu: (e: MouseEvent, g: GameSummary) => void;
    onfavorite: (g: GameSummary) => void;
  } = $props();

  type SortKey = Settings["ui"]["librarySort"];
  const ui = $derived(settings.value.ui);

  function sortBy(k: SortKey) {
    if (ui.librarySort === k) ui.librarySortDesc = !ui.librarySortDesc;
    else {
      ui.librarySort = k;
      ui.librarySortDesc = k !== "name";
    }
  }
</script>

{#snippet th(label: string, key: SortKey | null, cls = "")}
  <th class={cls} aria-sort={key && ui.librarySort === key ? (ui.librarySortDesc ? "descending" : "ascending") : undefined}>
    {#if key}
      <button class="sort" onclick={() => sortBy(key)}>
        {label}
        {#if ui.librarySort === key}<Icon name="chevron-down" size={12} class={ui.librarySortDesc ? "" : "flip"} />{/if}
      </button>
    {:else}{label}{/if}
  </th>
{/snippet}

<div class="card table-card">
  <table class="table">
    <thead>
      <tr>
        <th class="c-fav"><span class="sr-only">Favorite</span></th>
        {@render th("Game", "name")}
        {@render th("Platforms", null)}
        {@render th("Progress", "progress", "c-prog")}
        {#if ui.showPoints}{@render th("Points", null, "num")}{/if}
        {@render th("Last unlock", "recent")}
        {@render th("Playtime", "playtime", "num")}
      </tr>
    </thead>
    <tbody>
      {#each games as g (g.id)}
        {@const p = pct(g.unlocked, g.total)}
        <tr
          class:hidden-game={g.hidden}
          oncontextmenu={(e) => oncontextmenu(e, g)}
          ondblclick={() => go("/game/" + encodeURIComponent(g.id))}
        >
          <td class="c-fav">
            <button class="star" class:on={g.favorite} onclick={() => onfavorite(g)} aria-label="Toggle favorite" aria-pressed={g.favorite}>
              <Icon name={g.favorite ? "star-fill" : "star"} size={14} />
            </button>
          </td>
          <td>
            <a class="gname" href={gameHref(g.id)}>
              <Cover src={g.cover} name={g.name} class="thumb" />
              <span class="stack0">
                <span class="ellipsis nm">{g.name}</span>
                <span class="faint tiny row0">
                  {#if live.isPlaying(g.id)}<span class="playing">● Playing</span>{/if}
                  {#if g.runner}{runnerLabel(g.runner)}{/if}
                  {#if g.hidden}· hidden{/if}
                </span>
              </span>
            </a>
          </td>
          <td><div class="pls">{#each g.platforms as pl (pl)}<PlatformBadge id={pl} />{/each}</div></td>
          <td class="c-prog">
            {#if g.total > 0}
              <div class="prog">
                <ProgressBar value={p} height={5} />
                <span class="tiny muted num">{g.unlocked}/{g.total} · {p}%</span>
              </div>
            {:else}<span class="faint small">—</span>{/if}
          </td>
          {#if ui.showPoints}
            <td class="num small">{g.pointsTotal ? `${g.pointsUnlocked}/${g.pointsTotal}` : "—"}</td>
          {/if}
          <td class="small muted">{g.lastUnlockAt ? relTime(g.lastUnlockAt) : "—"}</td>
          <td class="num small muted">{fmtPlaytime(g.playtimeSec)}</td>
        </tr>
      {/each}
    </tbody>
  </table>
</div>

<style>
  .table-card {
    padding: 0.2rem 0.4rem;
    overflow-x: auto;
  }
  tr:hover td {
    background: var(--surface-2);
  }
  .hidden-game {
    opacity: 0.55;
  }
  .sort {
    border: 0;
    background: none;
    font: inherit;
    color: inherit;
    text-transform: inherit;
    letter-spacing: inherit;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 0.2rem;
    padding: 0;
  }
  .sort:hover {
    color: var(--text);
  }
  .sort :global(.flip) {
    transform: rotate(180deg);
  }
  .c-fav {
    width: 2rem;
    padding-right: 0 !important;
  }
  .c-prog {
    width: 14rem;
  }
  .num {
    text-align: right;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  th.num {
    text-align: right;
  }
  .star {
    border: 0;
    background: none;
    color: var(--text-faint);
    cursor: pointer;
    display: grid;
    place-items: center;
    padding: 0.2rem;
  }
  .star.on {
    color: var(--gold);
  }
  .gname {
    display: flex;
    align-items: center;
    gap: 0.65rem;
    color: var(--text);
    min-width: 0;
    max-width: 26rem;
  }
  .gname:hover .nm {
    color: var(--accent-strong);
  }
  .gname :global(.thumb) {
    width: 30px;
    height: 40px;
    border-radius: 4px;
    flex: none;
  }
  .stack0 {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .nm {
    font-weight: 600;
  }
  .row0 {
    display: flex;
    gap: 0.35rem;
  }
  .playing {
    color: var(--success);
    font-weight: 600;
  }
  .pls {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem;
  }
  .prog {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }
</style>
