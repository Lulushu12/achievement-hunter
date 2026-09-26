<script lang="ts">
  let {
    value = $bindable(0),
    min,
    max,
    step = 1,
    label,
    format = (v: number) => String(v),
  }: { value?: number; min: number; max: number; step?: number; label: string; format?: (v: number) => string } =
    $props();
</script>

<div class="range">
  <input type="range" {min} {max} {step} aria-label={label} bind:value />
  <output>{format(value)}</output>
</div>

<style>
  .range {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    min-width: 13rem;
  }
  input {
    flex: 1;
  }
  output {
    min-width: 3.6rem;
    text-align: right;
    font-variant-numeric: tabular-nums;
    font-size: 0.85rem;
    color: var(--text-dim);
  }
</style>
