<script lang="ts">
  import { platformInfo } from "$lib/format";

  let { id, long = false }: { id: string; long?: boolean } = $props();
  const p = $derived(platformInfo(id));
</script>

<span class="pb" style:--c={p.color} title={p.label}>
  <span class="dot"></span>{long ? p.label : p.short}
</span>

<style>
  .pb {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    font-size: 0.68rem;
    font-weight: 700;
    letter-spacing: 0.02em;
    padding: 0.08rem 0.4rem;
    border-radius: 4px;
    background: color-mix(in srgb, var(--c) 16%, rgb(0 0 0 / 0.35));
    color: color-mix(in srgb, var(--c) 70%, white);
    white-space: nowrap;
    line-height: 1.45;
    backdrop-filter: blur(4px);
  }
  :global([data-theme="light"]) .pb {
    background: color-mix(in srgb, var(--c) 18%, white);
    color: color-mix(in srgb, var(--c) 60%, black);
  }
  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--c);
  }
</style>
