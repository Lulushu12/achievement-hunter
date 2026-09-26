<script lang="ts">
  import { gameHref } from "$lib/stores/router.svelte";
  import { live } from "$lib/stores/live.svelte";
  import { pct, runnerLabel } from "$lib/format";
  import type { GameSummary } from "$lib/types";
  import Cover from "../../components/Cover.svelte";
  import Icon from "../../components/Icon.svelte";
  import PlatformBadge from "../../components/PlatformBadge.svelte";
  import ProgressBar from "../../components/ProgressBar.svelte";

  let {
    game,
    oncontextmenu,
    onmenu,
    onfavorite,
  }: {
    game: GameSummary;
    oncontextmenu: (e: MouseEvent) => void;
    onmenu: (e: MouseEvent) => void;
    onfavorite: () => void;
  } = $props();

  const p = $derived(pct(game.unlocked, game.total));
  const done = $derived(game.total > 0 && game.unlocked === game.total);
  const playing = $derived(live.isPlaying(game.id));
</script>

<div class="card-wrap" class:hidden-game={game.hidden}>
  <a class="gcard" class:done class:playing href={gameHref(game.id)} {oncontextmenu} aria-label="{game.name}, {game.unlocked} of {game.total} achievements">
    <div class="art">
      <Cover src={game.cover} name={game.name} class="cover-fill" />
      <div class="shade"></div>
      <div class="top">
        {#if playing}<span class="now"><span class="dot"></span>Playing</span>{/if}
        <span class="spacer"></span>
        {#if game.runner}<span class="runner">{runnerLabel(game.runner)}</span>{/if}
      </div>
      <div class="bottom">
        {#each game.platforms.slice(0, 3) as pl (pl)}<PlatformBadge id={pl} />{/each}
        {#if game.platforms.length > 3}<span class="more-pl">+{game.platforms.length - 3}</span>{/if}
      </div>
      {#if done}<div class="done-badge" title="Completed"><Icon name="trophy" size={14} /></div>{/if}
      {#if game.hidden}<div class="hidden-badge" title="Hidden"><Icon name="eye-off" size={13} /></div>{/if}
    </div>
    <div class="info">
      <div class="name ellipsis" title={game.name}>{game.name}</div>
      {#if game.total > 0}
        <ProgressBar value={p} height={5} label="{game.name} progress" />
        <div class="meta">
          <span><b>{game.unlocked}</b>/{game.total}</span>
          <span class="spacer"></span>
          <span>{p}%</span>
        </div>
      {:else}
        <div class="meta faint">No achievement list yet</div>
      {/if}
    </div>
  </a>
  <button
    class="fav"
    class:on={game.favorite}
    onclick={onfavorite}
    aria-label={game.favorite ? "Remove from favorites" : "Add to favorites"}
    aria-pressed={game.favorite}
  >
    <Icon name={game.favorite ? "star-fill" : "star"} size={15} />
  </button>
  <button class="menu-btn" onclick={onmenu} aria-label="More actions for {game.name}">
    <Icon name="more" size={16} />
  </button>
</div>

<style>
  .card-wrap {
    position: relative;
  }
  .hidden-game {
    opacity: 0.55;
  }
  .gcard {
    display: flex;
    flex-direction: column;
    border-radius: var(--r);
    overflow: hidden;
    background: var(--surface);
    border: 1px solid var(--border);
    color: var(--text);
    text-decoration: none;
    transition: transform 0.18s var(--ease), box-shadow 0.18s, border-color 0.18s;
    height: 100%;
  }
  .gcard:hover {
    transform: translateY(-3px);
    box-shadow: var(--shadow);
    border-color: var(--border-strong);
    text-decoration: none;
  }
  .gcard.done {
    border-color: color-mix(in srgb, var(--gold) 45%, var(--border));
  }
  .gcard.playing {
    border-color: var(--success);
    box-shadow: 0 0 0 1px var(--success), 0 0 18px color-mix(in srgb, var(--success) 30%, transparent);
  }
  .art {
    position: relative;
    aspect-ratio: 2 / 3;
  }
  .art :global(.cover-fill) {
    position: absolute;
    inset: 0;
  }
  .shade {
    position: absolute;
    inset: 0;
    background: linear-gradient(180deg, rgb(0 0 0 / 0.45) 0%, transparent 22%, transparent 70%, rgb(0 0 0 / 0.6) 100%);
    pointer-events: none;
  }
  .top {
    position: absolute;
    top: 0.45rem;
    left: 0.45rem;
    right: 0.45rem;
    display: flex;
    align-items: center;
    gap: 0.3rem;
    padding-left: 1.9rem;
  }
  .runner {
    font-size: 0.66rem;
    font-weight: 700;
    padding: 0.08rem 0.4rem;
    border-radius: 4px;
    background: rgb(0 0 0 / 0.55);
    color: #eee;
    backdrop-filter: blur(4px);
  }
  .now {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    font-size: 0.66rem;
    font-weight: 700;
    padding: 0.08rem 0.45rem;
    border-radius: 999px;
    background: var(--success);
    color: #06220d;
  }
  .now .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: #06220d;
    animation: blink 1.4s ease-in-out infinite;
  }
  @keyframes blink {
    50% {
      opacity: 0.25;
    }
  }
  .bottom {
    position: absolute;
    left: 0.45rem;
    bottom: 0.45rem;
    right: 0.45rem;
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem;
  }
  .more-pl {
    font-size: 0.66rem;
    color: #ddd;
    font-weight: 700;
  }
  .done-badge,
  .hidden-badge {
    position: absolute;
    right: 0.45rem;
    bottom: 0.45rem;
    width: 26px;
    height: 26px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: var(--gold);
    color: #3a2a00;
    box-shadow: 0 2px 8px rgb(0 0 0 / 0.4);
  }
  .hidden-badge {
    background: rgb(0 0 0 / 0.6);
    color: #ddd;
    right: auto;
    left: 0.45rem;
    bottom: 2rem;
  }
  .info {
    padding: 0.6rem 0.7rem 0.7rem;
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }
  .name {
    font-weight: 600;
    font-size: 0.9rem;
  }
  .meta {
    display: flex;
    font-size: 0.76rem;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
  }
  .meta b {
    color: var(--text);
    font-weight: 650;
  }
  .fav,
  .menu-btn {
    position: absolute;
    top: 0.4rem;
    width: 26px;
    height: 26px;
    border-radius: 50%;
    border: 0;
    display: grid;
    place-items: center;
    background: rgb(0 0 0 / 0.5);
    color: #fff;
    cursor: pointer;
    backdrop-filter: blur(4px);
    transition: opacity 0.15s, background 0.15s;
  }
  .fav {
    left: 0.4rem;
    opacity: 0;
  }
  .fav.on {
    opacity: 1;
    color: var(--gold);
  }
  .menu-btn {
    right: 0.4rem;
    opacity: 0;
  }
  .card-wrap:hover .fav,
  .card-wrap:hover .menu-btn,
  .fav:focus-visible,
  .menu-btn:focus-visible,
  .card-wrap:focus-within .fav,
  .card-wrap:focus-within .menu-btn {
    opacity: 1;
  }
  .card-wrap:hover .top .runner {
    opacity: 0;
  }
  .fav:hover,
  .menu-btn:hover {
    background: rgb(0 0 0 / 0.75);
  }
</style>
