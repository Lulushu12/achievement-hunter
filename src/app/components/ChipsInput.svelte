<script lang="ts">
  import Icon from "./Icon.svelte";

  let {
    values = $bindable<string[]>([]),
    placeholder = "Type and press Enter",
    label,
  }: { values?: string[]; placeholder?: string; label?: string } = $props();

  let draft = $state("");

  function add() {
    const parts = draft
      .split(/[,\n]/)
      .map((s) => s.trim())
      .filter(Boolean);
    const next = [...values];
    for (const p of parts) if (!next.some((v) => v.toLowerCase() === p.toLowerCase())) next.push(p);
    values = next;
    draft = "";
  }

  function remove(i: number) {
    values = values.filter((_, j) => j !== i);
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Enter" || e.key === ",") {
      e.preventDefault();
      add();
    } else if (e.key === "Backspace" && draft === "" && values.length) {
      remove(values.length - 1);
    }
  }
</script>

<div class="chips-input">
  {#each values as v, i (v)}
    <span class="tag">
      <span class="mono">{v}</span>
      <button type="button" onclick={() => remove(i)} aria-label="Remove {v}"><Icon name="x" size={12} /></button>
    </span>
  {/each}
  <input
    bind:value={draft}
    {onkeydown}
    onblur={() => draft.trim() && add()}
    placeholder={values.length ? "" : placeholder}
    aria-label={label}
  />
</div>

<style>
  .chips-input {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
    align-items: center;
    min-height: var(--ctl-h);
    padding: 0.25rem 0.4rem;
    background: var(--bg-elev);
    border: 1px solid var(--border-strong);
    border-radius: var(--r-sm);
    cursor: text;
  }
  .chips-input:focus-within {
    border-color: var(--accent);
    box-shadow: 0 0 0 3px var(--accent-soft);
  }
  .tag {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    padding: 0.1rem 0.25rem 0.1rem 0.5rem;
    background: var(--surface-3);
    border-radius: 4px;
    font-size: 0.85rem;
  }
  .tag button {
    border: 0;
    background: transparent;
    color: var(--text-faint);
    cursor: pointer;
    display: grid;
    place-items: center;
    padding: 0.1rem;
    border-radius: 3px;
  }
  .tag button:hover {
    color: var(--danger);
  }
  input {
    flex: 1;
    min-width: 8rem;
    border: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: 0.9rem;
    outline: none;
    height: 1.6rem;
  }
</style>
