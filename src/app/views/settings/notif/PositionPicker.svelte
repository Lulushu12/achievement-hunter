<script lang="ts">
  import type { ToastPosition } from "$lib/types";

  let { value = $bindable<ToastPosition>("bottom-center") }: { value?: ToastPosition } = $props();

  const POSITIONS: ToastPosition[] = ["top-left", "top-center", "top-right", "bottom-left", "bottom-center", "bottom-right"];
  const label = (p: string) => p.replace("-", " ");
</script>

<div class="screen" role="radiogroup" aria-label="Toast position">
  {#each POSITIONS as p (p)}
    <button
      type="button"
      role="radio"
      aria-checked={value === p}
      aria-label={label(p)}
      title={label(p)}
      class="slot {p}"
      onclick={() => (value = p)}
    >
      <span class="bar"></span>
    </button>
  {/each}
  <div class="stand"></div>
</div>

<style>
  .screen {
    position: relative;
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    grid-template-rows: repeat(2, 1fr);
    width: 180px;
    height: 110px;
    padding: 6px;
    gap: 4px;
    border: 2px solid var(--border-strong);
    border-radius: 8px;
    background: linear-gradient(135deg, var(--surface-2), var(--bg-elev));
    margin-bottom: 14px;
  }
  .stand {
    position: absolute;
    bottom: -12px;
    left: 50%;
    width: 50px;
    height: 8px;
    transform: translateX(-50%);
    border: 2px solid var(--border-strong);
    border-top: 0;
    border-radius: 0 0 6px 6px;
  }
  .slot {
    border: 1px dashed transparent;
    background: transparent;
    border-radius: 4px;
    cursor: pointer;
    display: flex;
    padding: 4px;
  }
  .slot:hover {
    border-color: var(--border-strong);
  }
  .slot.top-left, .slot.bottom-left { justify-content: flex-start; }
  .slot.top-center, .slot.bottom-center { justify-content: center; }
  .slot.top-right, .slot.bottom-right { justify-content: flex-end; }
  .slot.top-left, .slot.top-center, .slot.top-right { align-items: flex-start; }
  .slot.bottom-left, .slot.bottom-center, .slot.bottom-right { align-items: flex-end; }
  .bar {
    width: 70%;
    height: 9px;
    border-radius: 3px;
    background: var(--surface-3);
    transition: background 0.15s;
  }
  .slot[aria-checked="true"] .bar {
    background: var(--accent);
    box-shadow: 0 0 8px color-mix(in srgb, var(--accent) 60%, transparent);
  }
</style>
