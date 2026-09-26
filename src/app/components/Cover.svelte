<script lang="ts">
  import { img } from "$lib/api";
  import { initials, placeholderGradient } from "$lib/format";

  let { src, name, class: cls = "" }: { src: string | null | undefined; name: string; class?: string } = $props();

  let failed = $state(false);
  const url = $derived(img(src));

  $effect(() => {
    void url;
    failed = false;
  });
</script>

<div class="cover {cls}" style:background={url && !failed ? undefined : placeholderGradient(name)}>
  {#if url && !failed}
    <img src={url} alt="" loading="lazy" onerror={() => (failed = true)} />
  {:else}
    <span class="initials">{initials(name)}</span>
  {/if}
</div>

<style>
  .cover {
    position: relative;
    overflow: hidden;
    background: var(--surface-3);
    display: grid;
    place-items: center;
    container-type: inline-size;
  }
  img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .initials {
    font-weight: 800;
    font-size: clamp(0.8rem, 28cqw, 4rem);
    color: rgb(255 255 255 / 0.85);
    letter-spacing: 0.03em;
    text-shadow: 0 2px 12px rgb(0 0 0 / 0.35);
  }
</style>
