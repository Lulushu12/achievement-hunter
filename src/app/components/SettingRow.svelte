<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    label,
    hint,
    children,
    stacked = false,
  }: { label: string; hint?: string; children?: Snippet; stacked?: boolean } = $props();
</script>

<div class="srow" class:stacked>
  <div class="text">
    <div class="label">{label}</div>
    {#if hint}<div class="hint">{hint}</div>{/if}
  </div>
  <div class="ctl">{@render children?.()}</div>
</div>

<style>
  .srow {
    display: flex;
    align-items: center;
    gap: 1.2rem;
    padding: 0.75rem 0;
    border-bottom: 1px solid var(--border);
  }
  .srow:last-child {
    border-bottom: 0;
  }
  .srow.stacked {
    flex-direction: column;
    align-items: stretch;
    gap: 0.5rem;
  }
  .text {
    flex: 1;
    min-width: 0;
  }
  .label {
    font-weight: 550;
    font-size: 0.92rem;
  }
  .hint {
    font-size: 0.8rem;
    color: var(--text-faint);
    margin-top: 0.1rem;
  }
  .ctl {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    flex-wrap: wrap;
    justify-content: flex-end;
    min-width: 0;
  }
  .stacked .ctl {
    justify-content: flex-start;
  }
</style>
