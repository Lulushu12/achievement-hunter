<script lang="ts">
  let {
    value = $bindable("#ffffff"),
    label,
    swatches = [],
  }: { value?: string; label: string; swatches?: string[] } = $props();

  const isHex = $derived(/^#[0-9a-f]{6}$/i.test(value));
</script>

<div class="color-input">
  {#each swatches as s (s)}
    <button
      type="button"
      class="sw"
      class:on={value.toLowerCase() === s.toLowerCase()}
      style:background={s}
      aria-label="Use {s}"
      onclick={() => (value = s)}
    ></button>
  {/each}
  <label class="picker" style:background={value} title="Pick a colour">
    <input type="color" aria-label={label} value={isHex ? value : "#000000"} oninput={(e) => (value = e.currentTarget.value)} />
  </label>
  <input
    class="input mono hex"
    aria-label="{label} hex"
    {value}
    onchange={(e) => {
      const v = e.currentTarget.value.trim();
      if (v) value = v;
    }}
  />
</div>

<style>
  .color-input {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    flex-wrap: wrap;
  }
  .sw {
    width: 1.35rem;
    height: 1.35rem;
    border-radius: 50%;
    border: 2px solid transparent;
    cursor: pointer;
    padding: 0;
    box-shadow: inset 0 0 0 1px rgb(0 0 0 / 0.2);
  }
  .sw.on {
    border-color: var(--text);
  }
  .picker {
    position: relative;
    width: var(--ctl-h);
    height: var(--ctl-h);
    border-radius: var(--r-sm);
    border: 1px solid var(--border-strong);
    cursor: pointer;
    overflow: hidden;
  }
  .picker input {
    position: absolute;
    inset: 0;
    opacity: 0;
    cursor: pointer;
    width: 100%;
    height: 100%;
  }
  .picker:focus-within {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .hex {
    width: 7.2rem;
  }
</style>
