<script lang="ts">
  import type { ImportResult } from "$lib/types";
  import Icon from "../../components/Icon.svelte";

  let { result, onclose }: { result: ImportResult; onclose: () => void } = $props();

  const KIND = { pack: "Achievement pack", profile: "Friend profile", rules: "Detection rules" } as const;
</script>

<div class="card result" role="status">
  <div class="card-title">
    <Icon name="check" size={16} />Imported {KIND[result.kind] ?? result.kind}
    <span class="spacer"></span>
    <button class="btn ghost icon sm" onclick={onclose} aria-label="Dismiss"><Icon name="x" size={14} /></button>
  </div>
  {#if result.kind === "profile" && result.friend}
    <p class="small">
      <b>{result.friend.name}</b> <span class="mono faint">{result.friend.fingerprint}</span>
      {#if !result.friend.approved}— waiting for your approval on the <a href="#/friends">Friends</a> page.{/if}
    </p>
  {:else}
    <div class="nums">
      <div><b>{result.gamesAdded}</b><span>games</span></div>
      <div><b>{result.setsAdded}</b><span>lists</span></div>
      <div><b>{result.achievementsAdded}</b><span>achievements</span></div>
    </div>
  {/if}
  {#if result.messages.length}
    <ul class="msgs">
      {#each result.messages as m, i (i)}<li class="small muted">{m}</li>{/each}
    </ul>
  {/if}
</div>

<style>
  .result {
    border-color: color-mix(in srgb, var(--success) 40%, var(--border));
  }
  .card-title :global(.icon) {
    color: var(--success);
  }
  .nums {
    display: flex;
    gap: 1.6rem;
  }
  .nums div {
    display: flex;
    flex-direction: column;
  }
  .nums b {
    font-size: 1.3rem;
  }
  .nums span {
    font-size: 0.75rem;
    color: var(--text-faint);
  }
  .msgs {
    margin: 0.6rem 0 0;
    padding-left: 1.1rem;
  }
</style>
