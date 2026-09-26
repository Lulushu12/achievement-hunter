<script lang="ts">
  import { api } from "$lib/api";
  import { gameMenuItems, run } from "$lib/gameActions";
  import { live } from "$lib/stores/live.svelte";
  import { settings } from "$lib/stores/settings.svelte";
  import { menuFromButton, openMenu, type MenuItem } from "$lib/stores/ui.svelte";
  import { isTypingTarget } from "$lib/format";
  import type { Collection, GameSummary, Settings } from "$lib/types";
  import EmptyState from "../components/EmptyState.svelte";
  import ErrorBox from "../components/ErrorBox.svelte";
  import Icon from "../components/Icon.svelte";
  import CollectionModal from "./library/CollectionModal.svelte";
  import GameCard from "./library/GameCard.svelte";
  import GameTable from "./library/GameTable.svelte";
  import NowPlayingBanner from "./library/NowPlayingBanner.svelte";

  type UI = Settings["ui"];
  const ui = $derived(settings.value.ui);

  const COLLECTION_KEY = "ah.library.collection";
  let query = $state("");
  let collectionFilter = $state<number | null>(readCollection());
  let searchEl = $state<HTMLInputElement>();
  let collectionModal = $state<{ collection: Collection | null; addGameId: string | null } | null>(null);

  function readCollection(): number | null {
    try {
      const v = localStorage.getItem(COLLECTION_KEY);
      return v ? Number(v) : null;
    } catch {
      return null;
    }
  }

  $effect(() => {
    try {
      if (collectionFilter == null) localStorage.removeItem(COLLECTION_KEY);
      else localStorage.setItem(COLLECTION_KEY, String(collectionFilter));
    } catch {
      /* storage unavailable */
    }
  });

  $effect(() => {
    if (collectionFilter != null && live.gamesLoaded && !live.collections.some((c) => c.id === collectionFilter)) {
      collectionFilter = null;
    }
  });

  const FILTERS: { id: UI["libraryFilter"]; label: string }[] = [
    { id: "all", label: "All" },
    { id: "in_progress", label: "In progress" },
    { id: "completed", label: "Completed" },
    { id: "not_started", label: "Not started" },
    { id: "favorites", label: "Favorites" },
  ];

  const SORTS: { id: UI["librarySort"]; label: string }[] = [
    { id: "recent", label: "Recent activity" },
    { id: "name", label: "Name" },
    { id: "progress", label: "Progress" },
    { id: "playtime", label: "Playtime" },
    { id: "added", label: "Date added" },
  ];

  function ratio(g: GameSummary) {
    return g.total > 0 ? g.unlocked / g.total : -1;
  }
  function recent(g: GameSummary) {
    const a = g.lastUnlockAt ? Date.parse(g.lastUnlockAt) : 0;
    const b = g.lastPlayedAt ? Date.parse(g.lastPlayedAt) : 0;
    return Math.max(a || 0, b || 0, 0);
  }

  function matchesFilter(g: GameSummary, f: UI["libraryFilter"]) {
    switch (f) {
      case "in_progress":
        return g.unlocked > 0 && g.unlocked < g.total;
      case "completed":
        return g.total > 0 && g.unlocked === g.total;
      case "not_started":
        return g.unlocked === 0;
      case "favorites":
        return g.favorite;
      default:
        return true;
    }
  }

  const visible = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const list = live.games.filter(
      (g) =>
        (ui.showHiddenGames || !g.hidden) &&
        matchesFilter(g, ui.libraryFilter) &&
        (collectionFilter == null || g.collections.includes(collectionFilter)) &&
        (!q || g.name.toLowerCase().includes(q) || (g.sortName ?? "").toLowerCase().includes(q)),
    );
    const key = (g: GameSummary) => (g.sortName || g.name).toLowerCase();
    const cmp: Record<UI["librarySort"], (a: GameSummary, b: GameSummary) => number> = {
      name: (a, b) => key(a).localeCompare(key(b)),
      recent: (a, b) => recent(a) - recent(b),
      progress: (a, b) => ratio(a) - ratio(b) || a.unlocked - b.unlocked,
      playtime: (a, b) => a.playtimeSec - b.playtimeSec,
      added: (a, b) => Date.parse(a.addedAt) - Date.parse(b.addedAt),
    };
    const f = cmp[ui.librarySort] ?? cmp.name;
    const dir = ui.librarySortDesc ? -1 : 1;
    return [...list].sort((a, b) => dir * f(a, b) || key(a).localeCompare(key(b)));
  });

  const counts = $derived.by(() => {
    const base = live.games.filter((g) => ui.showHiddenGames || !g.hidden);
    const byCollection = new Map<number, number>();
    for (const g of base) for (const c of g.collections) byCollection.set(c, (byCollection.get(c) ?? 0) + 1);
    return { total: base.length, hidden: live.games.filter((g) => g.hidden).length, byCollection };
  });

  const totals = $derived.by(() => {
    let unlocked = 0;
    let total = 0;
    let done = 0;
    for (const g of visible) {
      unlocked += g.unlocked;
      total += g.total;
      if (g.total > 0 && g.unlocked === g.total) done++;
    }
    return { unlocked, total, done };
  });

  const filtersActive = $derived(
    !!query.trim() || ui.libraryFilter !== "all" || collectionFilter != null,
  );

  function clearFilters() {
    query = "";
    ui.libraryFilter = "all";
    collectionFilter = null;
  }

  function menuFor(g: GameSummary): MenuItem[] {
    return gameMenuItems(g, g.collections, {
      onNewCollection: () => (collectionModal = { collection: null, addGameId: g.id }),
    });
  }

  function toggleFavorite(g: GameSummary) {
    run("Couldn't update favorite", api.updateGame(g.id, { favorite: !g.favorite }));
  }

  function collectionMenu(e: MouseEvent, c: Collection) {
    openMenu(e, [
      { label: "Edit…", icon: "edit", onclick: () => (collectionModal = { collection: c, addGameId: null }) },
      { label: "Show only this", icon: "filter", onclick: () => (collectionFilter = c.id) },
    ]);
  }

  function onWindowKey(e: KeyboardEvent) {
    if (e.key === "/" && !isTypingTarget(e.target) && !e.ctrlKey && !e.metaKey) {
      e.preventDefault();
      searchEl?.focus();
      searchEl?.select();
    }
  }
</script>

<svelte:window onkeydown={onWindowKey} />

<div class="page">
  <div class="page-header">
    <div class="grow">
      <h1>Library</h1>
      <div class="sub">
        {#if live.gamesLoaded}
          {visible.length} game{visible.length === 1 ? "" : "s"}
          {#if totals.total > 0}· {totals.unlocked.toLocaleString()} / {totals.total.toLocaleString()} achievements · {totals.done} completed{/if}
        {:else}Loading…{/if}
      </div>
    </div>
    <a class="btn" href="#/discover">
      <Icon name="inbox" size={16} />Discover
      {#if live.newDiscovered}<span class="count-pill">{live.newDiscovered}</span>{/if}
    </a>
    <a class="btn primary" href="#/add"><Icon name="plus" size={16} />Add game</a>
  </div>

  <NowPlayingBanner />

  {#if live.gamesError}
    <ErrorBox error={"Couldn't load your library: " + live.gamesError} onretry={() => live.refreshGames()} />
  {/if}

  <div class="toolbar">
    <div class="search-box grow">
      <Icon name="search" size={16} />
      <input
        class="input"
        type="search"
        placeholder="Search games"
        aria-label="Search games"
        bind:value={query}
        bind:this={searchEl}
        onkeydown={(e) => {
          if (e.key === "Escape") {
            query = "";
            searchEl?.blur();
          }
        }}
      />
      {#if !query}<span class="kbd">/</span>{/if}
    </div>
    <div class="segmented" role="group" aria-label="Filter">
      {#each FILTERS as f (f.id)}
        <button aria-pressed={ui.libraryFilter === f.id} onclick={() => (ui.libraryFilter = f.id)}>{f.label}</button>
      {/each}
    </div>
  </div>

  <div class="toolbar">
    <div class="chips" role="group" aria-label="Collections">
      <button class="chip" aria-pressed={collectionFilter == null} onclick={() => (collectionFilter = null)}>
        All games <span class="count">{counts.total}</span>
      </button>
      {#each live.collections as c (c.id)}
        <button
          class="chip"
          aria-pressed={collectionFilter === c.id}
          onclick={() => (collectionFilter = collectionFilter === c.id ? null : c.id)}
          oncontextmenu={(e) => collectionMenu(e, c)}
          ondblclick={() => (collectionModal = { collection: c, addGameId: null })}
          title="Right-click or double-click to edit"
        >
          <span class="cdot" style:background={c.color}></span>{c.name}
          <span class="count">{counts.byCollection.get(c.id) ?? 0}</span>
        </button>
      {/each}
      <button class="chip dashed" onclick={() => (collectionModal = { collection: null, addGameId: null })}>
        <Icon name="plus" size={13} />Collection
      </button>
    </div>
    <span class="spacer"></span>
    <label class="row small muted hid">
      <input type="checkbox" bind:checked={ui.showHiddenGames} />
      Show hidden{#if counts.hidden}&nbsp;<span class="faint">({counts.hidden})</span>{/if}
    </label>
    <div class="row sortgrp">
      <select class="select" aria-label="Sort by" bind:value={ui.librarySort}>
        {#each SORTS as s (s.id)}<option value={s.id}>{s.label}</option>{/each}
      </select>
      <button
        class="btn icon"
        onclick={() => (ui.librarySortDesc = !ui.librarySortDesc)}
        aria-label={ui.librarySortDesc ? "Descending" : "Ascending"}
        title={ui.librarySortDesc ? "Descending" : "Ascending"}
      >
        <Icon name={ui.librarySortDesc ? "sort" : "sort-up"} size={16} />
      </button>
    </div>
    {#if ui.libraryView === "grid"}
      <input
        type="range"
        min="140"
        max="340"
        step="10"
        class="size"
        aria-label="Card size"
        title="Card size"
        bind:value={ui.cardSize}
      />
    {/if}
    <div class="segmented" role="group" aria-label="View">
      <button aria-pressed={ui.libraryView === "grid"} onclick={() => (ui.libraryView = "grid")} aria-label="Grid view" title="Grid">
        <Icon name="grid" size={15} />
      </button>
      <button aria-pressed={ui.libraryView === "list"} onclick={() => (ui.libraryView = "list")} aria-label="List view" title="List">
        <Icon name="list" size={15} />
      </button>
    </div>
  </div>

  {#if !live.gamesLoaded}
    <div class="grid" style:--card="{ui.cardSize}px">
      {#each Array(8) as _, i (i)}
        <div class="skel-card">
          <div class="skeleton" style="aspect-ratio: 2/3"></div>
          <div class="skeleton" style="height: 0.9rem; width: 70%"></div>
          <div class="skeleton" style="height: 0.4rem"></div>
        </div>
      {/each}
    </div>
  {:else if live.games.length === 0}
    <EmptyState
      icon="trophy"
      title="Your library is empty"
      text="Scan your Steam, Lutris, Heroic and Wine installs to find games automatically, or search online achievement lists (Steam, Xbox 360, PlayStation, retro…) and add games by hand."
    >
      <a class="btn primary" href="#/discover">
        <Icon name="inbox" size={16} />Discover installed games
        {#if live.newDiscovered}<span class="count-pill">{live.newDiscovered}</span>{/if}
      </a>
      <a class="btn" href="#/add"><Icon name="search" size={16} />Find achievement lists</a>
    </EmptyState>
  {:else if visible.length === 0}
    <EmptyState icon="filter" compact title="No games match" text="Try a different search, filter or collection.">
      {#if filtersActive}<button class="btn" onclick={clearFilters}>Clear filters</button>{/if}
      {#if query.trim()}
        <a class="btn" href="#/add?q={encodeURIComponent(query.trim())}"><Icon name="search" size={15} />Search lists for “{query.trim()}”</a>
      {/if}
    </EmptyState>
  {:else if ui.libraryView === "list"}
    <GameTable games={visible} oncontextmenu={(e, g) => openMenu(e, menuFor(g))} onfavorite={toggleFavorite} />
  {:else}
    <div class="grid" style:--card="{ui.cardSize}px">
      {#each visible as g (g.id)}
        <GameCard
          game={g}
          oncontextmenu={(e) => openMenu(e, menuFor(g))}
          onmenu={(e) => menuFromButton(e, menuFor(g))}
          onfavorite={() => toggleFavorite(g)}
        />
      {/each}
    </div>
  {/if}
</div>

{#if collectionModal}
  <CollectionModal
    collection={collectionModal.collection}
    addGameId={collectionModal.addGameId}
    onclose={() => (collectionModal = null)}
  />
{/if}

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(var(--card), 1fr));
    gap: calc(var(--gap) * 1.4);
  }
  .skel-card {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
  .chip.dashed {
    border-style: dashed;
  }
  .cdot {
    width: 9px;
    height: 9px;
    border-radius: 50%;
  }
  .hid {
    gap: 0.35rem;
    cursor: pointer;
    white-space: nowrap;
  }
  .sortgrp {
    gap: 0.3rem;
  }
  .size {
    width: 7rem;
  }
</style>
