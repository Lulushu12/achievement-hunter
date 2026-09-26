<script lang="ts">
  import { live } from "$lib/stores/live.svelte";
  import { gameHref } from "$lib/stores/router.svelte";
  import { pct, relTime } from "$lib/format";
  import Cover from "../../components/Cover.svelte";
  import ProgressBar from "../../components/ProgressBar.svelte";
</script>

{#each live.nowPlaying as np (np.gameId + np.pid)}
  {@const g = live.games.find((x) => x.id === np.gameId)}
  <a class="np" href={gameHref(np.gameId)}>
    <div class="bg">
      <Cover src={g?.cover} name={np.gameName} class="bg-cover" />
    </div>
    <Cover src={g?.cover} name={np.gameName} class="np-cover" />
    <div class="txt grow">
      <div class="kicker"><span class="pulse"></span>Now playing · tracking achievements</div>
      <div class="title ellipsis">{np.gameName}</div>
      <div class="faint small">Started {relTime(np.startedAt)} · PID {np.pid}</div>
    </div>
    {#if g && g.total > 0}
      <div class="prog">
        <div class="big">{g.unlocked}<span class="faint">/{g.total}</span></div>
        <ProgressBar value={pct(g.unlocked, g.total)} height={5} />
      </div>
    {/if}
  </a>
{/each}

<style>
  .np {
    position: relative;
    display: flex;
    align-items: center;
    gap: 1rem;
    padding: 0.9rem 1.1rem;
    border-radius: var(--r-lg);
    overflow: hidden;
    border: 1px solid color-mix(in srgb, var(--success) 40%, var(--border));
    background: var(--surface);
    color: var(--text);
    text-decoration: none;
  }
  .np:hover {
    text-decoration: none;
    border-color: var(--success);
  }
  .bg {
    position: absolute;
    inset: 0;
    opacity: 0.25;
    filter: blur(24px) saturate(1.3);
    transform: scale(1.3);
    pointer-events: none;
  }
  .bg :global(.bg-cover) {
    width: 100%;
    height: 100%;
  }
  .np > :global(.np-cover) {
    width: 48px;
    height: 64px;
    border-radius: 6px;
    flex: none;
    position: relative;
  }
  .txt,
  .prog {
    position: relative;
  }
  .kicker {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    font-size: 0.72rem;
    text-transform: uppercase;
    letter-spacing: 0.07em;
    color: var(--success);
    font-weight: 700;
  }
  .pulse {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--success);
    animation: pulse 1.8s ease-out infinite;
  }
  @keyframes pulse {
    0% {
      box-shadow: 0 0 0 0 color-mix(in srgb, var(--success) 60%, transparent);
    }
    100% {
      box-shadow: 0 0 0 9px transparent;
    }
  }
  .title {
    font-size: 1.15rem;
    font-weight: 700;
  }
  .prog {
    width: 9rem;
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    text-align: right;
  }
  .big {
    font-size: 1.2rem;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }
</style>
