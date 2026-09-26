<script lang="ts">
  import { api, img } from "$lib/api";
  import { errMsg } from "$lib/format";
  import type { Game, SearchResult, Suggestion } from "$lib/types";
  import Icon from "../../components/Icon.svelte";
  import PlatformBadge from "../../components/PlatformBadge.svelte";
  import PreviewModal from "../add/PreviewModal.svelte";

  let { game }: { game: Game } = $props();

  let items = $state<Suggestion[] | null>(null);
  let error = $state<string | null>(null);
  let preview = $state<SearchResult | null>(null);

  $effect(() => {
    const id = game.id;
    items = null;
    error = null;
    api
      .suggestLists(id)
      .then((r) => (items = r))
      .catch((e) => (error = errMsg(e)));
  });

  function label(c: number): string {
    if (c >= 0.999) return "Best match";
    if (c >= 0.7) return "Likely";
    return "Possible";
  }
</script>

<section class="card suggest">
  <div class="head">
    <Icon name="sparkle" size={16} />
    <span class="title">Suggested lists</span>
    <span class="faint tiny">matched by name{game.installPath ? " and install folder" : ""}</span>
  </div>
  {#if error}
    <p class="faint small">Couldn't search right now: {error}</p>
  {:else if !items}
    {#each Array(3) as _, i (i)}<div class="skeleton" style="height: 2.6rem; margin-top: 0.4rem"></div>{/each}
  {:else if items.length === 0}
    <p class="faint small">No matching lists found. Try "Find achievement lists" with a different name, or create a custom list.</p>
  {:else}
    <ul>
      {#each items as s (s.result.source + s.result.sourceRef)}
        <li>
          <button class="row" onclick={() => (preview = s.result)} title={s.reason}>
            <div class="thumb">
              {#if s.result.coverUrl}<img src={img(s.result.coverUrl)} alt="" loading="lazy" />{:else}<Icon name="gamepad" size={16} />{/if}
            </div>
            <div class="grow">
              <div class="t ellipsis">{s.result.title}</div>
              <div class="faint tiny ellipsis">{s.reason}</div>
            </div>
            <PlatformBadge id={s.result.platform} long />
            {#if s.result.achievementCount != null}
              <span class="cnt"><Icon name="trophy" size={13} />{s.result.achievementCount}</span>
            {/if}
            <span class="conf" data-level={s.confidence >= 0.999 ? "best" : s.confidence >= 0.7 ? "likely" : "possible"}>
              {label(s.confidence)}
            </span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</section>

{#if preview}
  <PreviewModal result={preview} attachTo={game.id} onclose={() => (preview = null)} />
{/if}

<style>
  .suggest {
    margin-bottom: 1rem;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    margin-bottom: 0.4rem;
  }
  .title {
    font-weight: 600;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    width: 100%;
    padding: 0.45rem 0.5rem;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: inherit;
    text-align: left;
    cursor: pointer;
  }
  .row:hover,
  .row:focus-visible {
    background: color-mix(in srgb, var(--accent) 10%, transparent);
  }
  .thumb {
    width: 2.2rem;
    height: 2.2rem;
    border-radius: 6px;
    overflow: hidden;
    display: grid;
    place-items: center;
    background: color-mix(in srgb, var(--text) 8%, transparent);
    flex: none;
  }
  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .cnt {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    font-size: 0.8rem;
    opacity: 0.8;
  }
  .conf {
    font-size: 0.72rem;
    padding: 0.1rem 0.45rem;
    border-radius: 999px;
    white-space: nowrap;
    border: 1px solid color-mix(in srgb, var(--text) 20%, transparent);
  }
  .conf[data-level="best"] {
    border-color: var(--accent);
    color: var(--accent);
  }
  .conf[data-level="possible"] {
    opacity: 0.7;
  }
</style>
