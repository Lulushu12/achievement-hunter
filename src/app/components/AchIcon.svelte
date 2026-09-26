<script lang="ts">
  import { img } from "$lib/api";
  import Icon from "./Icon.svelte";

  let {
    icon,
    iconLocked = null,
    locked = false,
    secret = false,
    size = 48,
  }: { icon: string | null; iconLocked?: string | null; locked?: boolean; secret?: boolean; size?: number } = $props();

  let failed = $state(false);
  const useLockedArt = $derived(locked && !!iconLocked);
  const src = $derived(img(useLockedArt ? iconLocked : icon));

  $effect(() => {
    void src;
    failed = false;
  });
</script>

<div class="ach-icon" class:grey={locked && !useLockedArt} style:width="{size}px" style:height="{size}px">
  {#if secret}
    <span class="ph"><Icon name="eye-off" size={size * 0.4} /></span>
  {:else if src && !failed}
    <img {src} alt="" loading="lazy" onerror={() => (failed = true)} />
  {:else}
    <span class="ph"><Icon name="trophy" size={size * 0.45} /></span>
  {/if}
  {#if locked}
    <span class="lock"><Icon name="lock" size={Math.max(10, size * 0.24)} /></span>
  {/if}
</div>

<style>
  .ach-icon {
    position: relative;
    flex: none;
    border-radius: 8px;
    overflow: hidden;
    background: var(--surface-3);
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .grey img {
    filter: grayscale(1) brightness(0.7);
  }
  .ph {
    width: 100%;
    height: 100%;
    display: grid;
    place-items: center;
    color: var(--text-faint);
  }
  .lock {
    position: absolute;
    right: 2px;
    bottom: 2px;
    background: rgb(0 0 0 / 0.65);
    color: #fff;
    border-radius: 4px;
    padding: 1px;
    display: grid;
    place-items: center;
  }
</style>
