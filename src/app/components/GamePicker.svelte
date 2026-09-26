<script lang="ts">
  import { live } from "$lib/stores/live.svelte";
  import Cover from "./Cover.svelte";
  import Icon from "./Icon.svelte";

  let {
    value = $bindable<string | null>(null),
    label = "Game",
    up = false,
  }: { value?: string | null; label?: string; up?: boolean } = $props();

  let query = $state("");
  let openList = $state(false);
  let active = $state(0);
  const listId = `gp-${Math.random().toString(36).slice(2, 8)}`;

  const selected = $derived(live.games.find((g) => g.id === value) ?? null);
  const matches = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const all = [...live.games].sort((a, b) => a.name.localeCompare(b.name));
    return (q ? all.filter((g) => g.name.toLowerCase().includes(q)) : all).slice(0, 60);
  });

  function choose(id: string) {
    value = id;
    query = "";
    openList = false;
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      openList = true;
      active = Math.min(active + 1, matches.length - 1);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      active = Math.max(active - 1, 0);
    } else if (e.key === "Enter" && openList && matches[active]) {
      e.preventDefault();
      choose(matches[active].id);
    } else if (e.key === "Escape" && openList) {
      e.stopPropagation();
      openList = false;
    }
  }
</script>

<div class="picker">
  <div class="search-box">
    <Icon name="search" size={15} />
    <input
      class="input"
      class:has-sel={!!selected}
      role="combobox"
      aria-label={label}
      aria-expanded={openList}
      aria-controls={listId}
      placeholder={selected ? selected.name : "Search your library…"}
      bind:value={query}
      onfocus={() => (openList = true)}
      oninput={() => {
        openList = true;
        active = 0;
      }}
      onblur={() => setTimeout(() => (openList = false), 150)}
      {onkeydown}
    />
  </div>
  {#if selected && !openList && !up}
    <div class="sel">
      <Cover src={selected.cover} name={selected.name} class="mini" />
      <span class="ellipsis">{selected.name}</span>
      <span class="faint small">{selected.unlocked}/{selected.total}</span>
    </div>
  {/if}
  {#if openList}
    <ul class="list" class:up id={listId} role="listbox">
      {#each matches as g, i (g.id)}
        <li
          role="option"
          aria-selected={g.id === value}
          class:active={i === active}
          onmousedown={(e) => {
            e.preventDefault();
            choose(g.id);
          }}
        >
          <Cover src={g.cover} name={g.name} class="mini" />
          <span class="grow ellipsis">{g.name}</span>
          <span class="faint small">{g.unlocked}/{g.total}</span>
        </li>
      {:else}
        <li class="none faint">No matching games</li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .picker {
    position: relative;
    min-width: 16rem;
  }
  .has-sel::placeholder {
    color: var(--text);
  }
  .sel {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    margin-top: 0.4rem;
    font-size: 0.87rem;
  }
  .picker :global(.mini) {
    width: 26px;
    height: 26px;
    border-radius: 4px;
    flex: none;
  }
  .list {
    position: absolute;
    z-index: 20;
    top: calc(var(--ctl-h) + 4px);
    left: 0;
    right: 0;
    max-height: 260px;
    overflow: auto;
    list-style: none;
    margin: 0;
    padding: 0.25rem;
    background: var(--surface-2);
    border: 1px solid var(--border-strong);
    border-radius: var(--r);
    box-shadow: var(--shadow);
  }
  .list.up {
    top: auto;
    bottom: calc(100% + 4px);
  }
  li {
    display: flex;
    align-items: center;
    gap: 0.55rem;
    padding: 0.35rem 0.45rem;
    border-radius: var(--r-sm);
    cursor: pointer;
    font-size: 0.87rem;
  }
  li.active,
  li:hover {
    background: var(--surface-3);
  }
  li[aria-selected="true"] {
    color: var(--accent-strong);
  }
  li.none {
    cursor: default;
  }
</style>
