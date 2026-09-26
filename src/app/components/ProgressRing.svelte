<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    value,
    size = 56,
    stroke = 5,
    color = "var(--accent)",
    children,
  }: { value: number; size?: number; stroke?: number; color?: string; children?: Snippet } = $props();

  const r = $derived((size - stroke) / 2);
  const c = $derived(2 * Math.PI * r);
  const off = $derived(c * (1 - Math.max(0, Math.min(100, value)) / 100));
</script>

<div class="ring" style:width="{size}px" style:height="{size}px" role="img" aria-label="{Math.round(value)}% complete">
  <svg width={size} height={size} viewBox="0 0 {size} {size}">
    <circle cx={size / 2} cy={size / 2} {r} fill="none" stroke="var(--surface-3)" stroke-width={stroke} />
    <circle
      cx={size / 2}
      cy={size / 2}
      {r}
      fill="none"
      stroke={value >= 100 ? "var(--gold)" : color}
      stroke-width={stroke}
      stroke-linecap="round"
      stroke-dasharray={c}
      stroke-dashoffset={off}
      transform="rotate(-90 {size / 2} {size / 2})"
    />
  </svg>
  <div class="label">
    {#if children}{@render children()}{:else}{Math.round(value)}%{/if}
  </div>
</div>

<style>
  .ring {
    position: relative;
    flex: none;
  }
  circle {
    transition: stroke-dashoffset 0.6s var(--ease);
  }
  .label {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    font-weight: 700;
    font-size: 0.8rem;
  }
</style>
