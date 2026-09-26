<script lang="ts">
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, img } from "$lib/api";
  import { errMsg, PLATFORMS, sourceLabel } from "$lib/format";
  import { live } from "$lib/stores/live.svelte";
  import { go, route } from "$lib/stores/router.svelte";
  import { notify } from "$lib/stores/ui.svelte";
  import type { ImportResult, SearchResult } from "$lib/types";
  import EmptyState from "../components/EmptyState.svelte";
  import ErrorBox from "../components/ErrorBox.svelte";
  import Icon from "../components/Icon.svelte";
  import PlatformBadge from "../components/PlatformBadge.svelte";
  import ImportResultCard from "./add/ImportResultCard.svelte";
  import PreviewModal from "./add/PreviewModal.svelte";

  let query = $state(route.query.get("q") ?? "");
  let platform = $state<string | null>(route.query.get("platform"));
  const attachTo = $derived(route.query.get("attach"));
  const attachGame = $derived(attachTo ? live.games.find((g) => g.id === attachTo) : null);

  let results = $state<SearchResult[] | null>(null);
  let searching = $state(false);
  let error = $state<string | null>(null);
  let searchedFor = $state("");
  let preview = $state<SearchResult | null>(null);
  let inputEl = $state<HTMLInputElement>();

  let customName = $state("");
  let creating = $state(false);
  let importing = $state(false);
  let importResult = $state<ImportResult | null>(null);
  let seq = 0;

  async function search() {
    const q = query.trim();
    if (!q) return;
    const my = ++seq;
    searching = true;
    error = null;
    try {
      const r = await api.searchLists(q, platform);
      if (my !== seq) return;
      results = r;
      searchedFor = q;
    } catch (e) {
      if (my !== seq) return;
      error = errMsg(e);
      results = null;
    }
    searching = false;
  }

  onMount(() => {
    if (query.trim()) search();
    else inputEl?.focus();
  });

  function setPlatform(p: string | null) {
    platform = platform === p ? null : p;
    if (query.trim()) search();
  }

  const SOURCE_ORDER = ["steam_local", "steam_community", "exophase", "retroachievements"];
  const groups = $derived.by(() => {
    const m = new Map<string, SearchResult[]>();
    for (const r of results ?? []) {
      const arr = m.get(r.source) ?? [];
      arr.push(r);
      m.set(r.source, arr);
    }
    const rank = (s: string) => (SOURCE_ORDER.indexOf(s) + 1 || 99);
    return [...m.entries()].sort((a, b) => rank(a[0]) - rank(b[0]));
  });

  async function createCustom(e: Event) {
    e.preventDefault();
    const name = customName.trim();
    if (!name) return;
    creating = true;
    try {
      const id = await api.createGame(name);
      customName = "";
      live.refreshGames();
      notify.ok("Game created", "Add a custom list or find an official one.");
      go("/game/" + encodeURIComponent(id));
    } catch (err) {
      notify.error("Couldn't create game", errMsg(err));
    }
    creating = false;
  }

  async function importFile() {
    try {
      const path = await open({
        multiple: false,
        directory: false,
        filters: [
          { name: "Packs, profiles & rules", extensions: ["json", "toml", "yaml", "yml", "ahpack", "ahprofile", "zip"] },
          { name: "All files", extensions: ["*"] },
        ],
      });
      if (typeof path !== "string") return;
      importing = true;
      importResult = await api.importFile(path);
      live.refreshGames();
      live.refreshFriends();
    } catch (e) {
      notify.error("Import failed", errMsg(e));
    }
    importing = false;
  }
</script>

<div class="page">
  <div class="page-header">
    <div class="grow">
      <h1>Add games</h1>
      <div class="sub">Search online achievement lists, create your own, or import a file.</div>
    </div>
  </div>

  {#if attachTo}
    <div class="info-box">
      <Icon name="link" size={16} />
      <span class="grow">
        Lists you pick will be attached to <b>{attachGame?.name ?? attachTo}</b>.
      </span>
      <a class="btn sm" href="#/game/{encodeURIComponent(attachTo)}">Back to game</a>
      <button class="btn ghost sm" onclick={() => go("/add", { q: query })}>Add as new game instead</button>
    </div>
  {/if}

  <form
    class="search-row"
    onsubmit={(e) => {
      e.preventDefault();
      search();
    }}
  >
    <div class="search-box grow big">
      <Icon name="search" size={18} />
      <input
        class="input"
        bind:this={inputEl}
        bind:value={query}
        placeholder="Game name, Steam appid, or a Steam / Exophase / RetroAchievements URL"
        aria-label="Search achievement lists"
      />
    </div>
    <button class="btn primary big-btn" type="submit" disabled={!query.trim() || searching}>
      {#if searching}<Icon name="refresh" size={16} class="spin" />{:else}<Icon name="search" size={16} />{/if}
      Search
    </button>
  </form>

  <div class="chips" role="group" aria-label="Platform">
    <button class="chip" aria-pressed={platform === null} onclick={() => setPlatform(null)}>All platforms</button>
    {#each PLATFORMS as p (p.id)}
      <button class="chip" aria-pressed={platform === p.id} onclick={() => setPlatform(p.id)}>
        <span class="pdot" style:background={p.color}></span>{p.label}
      </button>
    {/each}
  </div>

  <ErrorBox {error} onretry={search} />

  {#if searching && !results}
    <div class="stack">
      {#each Array(5) as _, i (i)}<div class="skeleton" style="height: 58px"></div>{/each}
    </div>
  {:else if results}
    {#if results.length === 0}
      <EmptyState
        compact
        icon="search"
        title="No lists found for “{searchedFor}”"
        text="Try another spelling, remove the platform filter, paste a direct URL — or create a custom game below."
      />
    {:else}
      <div class="results" class:dim={searching}>
        {#each groups as [source, items] (source)}
          <section>
            <h3 class="grp">{sourceLabel(source)} <span class="faint">{items.length}</span></h3>
            <ul class="card list">
              {#each items as r (r.source + r.sourceRef)}
                <li>
                  <button class="res" onclick={() => (preview = r)}>
                    <div class="thumb">
                      {#if r.coverUrl}<img src={img(r.coverUrl)} alt="" loading="lazy" />{:else}<Icon name="gamepad" size={18} />{/if}
                    </div>
                    <div class="grow">
                      <div class="t ellipsis">{r.title}</div>
                      <div class="faint tiny ellipsis">{r.url ?? r.sourceRef}</div>
                    </div>
                    <PlatformBadge id={r.platform} long />
                    {#if r.achievementCount != null}
                      <span class="cnt"><Icon name="trophy" size={13} />{r.achievementCount}</span>
                    {/if}
                    <Icon name="chevron-right" size={16} class="chev" />
                  </button>
                </li>
              {/each}
            </ul>
          </section>
        {/each}
      </div>
    {/if}
  {/if}

  <div class="cards">
    <form class="card stack" onsubmit={createCustom}>
      <div class="card-title"><Icon name="edit" size={16} />Create a custom game</div>
      <p class="muted small">For games with no online list — or to track your own challenges. You can add achievements by hand afterwards.</p>
      <div class="row">
        <input class="input grow" placeholder="Game name" aria-label="Custom game name" bind:value={customName} />
        <button class="btn" type="submit" disabled={!customName.trim() || creating}><Icon name="plus" size={15} />Create</button>
      </div>
    </form>
    <div class="card stack">
      <div class="card-title"><Icon name="download" size={16} />Import a file</div>
      <p class="muted small">Achievement packs (lists shared by others), a friend's profile, or a detection rules file.</p>
      <div><button class="btn" onclick={importFile} disabled={importing}><Icon name="file" size={15} />Import file…</button></div>
    </div>
  </div>

  {#if importResult}
    <ImportResultCard result={importResult} onclose={() => (importResult = null)} />
  {/if}
</div>

{#if preview}
  <PreviewModal result={preview} {attachTo} onclose={() => (preview = null)} />
{/if}

<style>
  .search-row {
    display: flex;
    gap: 0.5rem;
  }
  .big .input {
    height: 2.9rem;
    font-size: 1rem;
    padding-left: 2.5rem;
  }
  .big > :global(.icon) {
    left: 0.8rem;
  }
  .big-btn {
    height: 2.9rem;
    padding: 0 1.3rem;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
  .pdot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
  .results {
    display: flex;
    flex-direction: column;
    gap: 1.2rem;
    transition: opacity 0.2s;
  }
  .results.dim {
    opacity: 0.5;
  }
  .grp {
    font-size: 0.8rem;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--text-dim);
    margin-bottom: 0.5rem;
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    overflow: hidden;
  }
  .list li + li {
    border-top: 1px solid var(--border);
  }
  .res {
    display: flex;
    align-items: center;
    gap: 0.8rem;
    width: 100%;
    padding: 0.6rem 0.9rem;
    border: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .res:hover {
    background: var(--surface-2);
  }
  .thumb {
    width: 64px;
    height: 36px;
    border-radius: 5px;
    overflow: hidden;
    background: var(--surface-3);
    display: grid;
    place-items: center;
    color: var(--text-faint);
    flex: none;
  }
  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .t {
    font-weight: 600;
  }
  .cnt {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    font-size: 0.82rem;
    color: var(--text-dim);
    min-width: 3.2rem;
    justify-content: flex-end;
  }
  .res :global(.chev) {
    color: var(--text-faint);
  }
  .cards {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: calc(var(--gap) * 1.4);
    margin-top: 0.6rem;
  }
  @media (max-width: 900px) {
    .cards {
      grid-template-columns: 1fr;
    }
  }
</style>
