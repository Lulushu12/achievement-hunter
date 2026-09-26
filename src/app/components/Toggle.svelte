<script lang="ts">
  let {
    checked = $bindable(false),
    label,
    disabled = false,
    onchange,
  }: { checked?: boolean; label: string; disabled?: boolean; onchange?: (v: boolean) => void } = $props();
</script>

<button
  type="button"
  class="switch"
  role="switch"
  aria-checked={checked}
  aria-label={label}
  {disabled}
  onclick={() => {
    checked = !checked;
    onchange?.(checked);
  }}
>
  <span class="knob"></span>
</button>

<style>
  .switch {
    flex: none;
    position: relative;
    width: 2.4rem;
    height: 1.4rem;
    border-radius: 999px;
    border: 1px solid var(--border-strong);
    background: var(--surface-3);
    cursor: pointer;
    padding: 0;
    transition: background 0.18s, border-color 0.18s;
  }
  .switch[aria-checked="true"] {
    background: var(--accent);
    border-color: transparent;
  }
  .switch:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
  .knob {
    position: absolute;
    top: 50%;
    left: 0.15rem;
    width: 1.05rem;
    height: 1.05rem;
    border-radius: 50%;
    background: #fff;
    transform: translateY(-50%);
    transition: left 0.18s var(--ease);
    box-shadow: 0 1px 3px rgb(0 0 0 / 0.3);
  }
  .switch[aria-checked="true"] .knob {
    left: calc(100% - 1.2rem);
  }
</style>
