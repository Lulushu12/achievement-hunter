<script lang="ts">
  let { value, height = 6, label }: { value: number; height?: number; label?: string } = $props();
  const v = $derived(Math.max(0, Math.min(100, value)));
</script>

<div
  class="bar"
  style:height="{height}px"
  role="progressbar"
  aria-valuenow={Math.round(v)}
  aria-valuemin={0}
  aria-valuemax={100}
  aria-label={label ?? "Progress"}
>
  <div class="fill" class:done={v >= 100} style:width="{v}%"></div>
</div>

<style>
  .bar {
    width: 100%;
    background: var(--surface-3);
    border-radius: 999px;
    overflow: hidden;
  }
  .fill {
    height: 100%;
    background: var(--accent);
    border-radius: inherit;
    transition: width 0.5s var(--ease);
  }
  .fill.done {
    background: linear-gradient(90deg, var(--gold), color-mix(in srgb, var(--gold) 70%, white));
  }
</style>
