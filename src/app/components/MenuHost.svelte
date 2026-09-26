<script lang="ts">
  import { menuState, type MenuItem } from "$lib/stores/ui.svelte";
  import Icon, { type IconName } from "./Icon.svelte";

  let el = $state<HTMLDivElement>();
  let pos = $state({ x: 0, y: 0 });

  $effect(() => {
    const m = menuState.current;
    if (!m || !el) return;
    const r = el.getBoundingClientRect();
    pos = {
      x: Math.max(8, Math.min(m.x, window.innerWidth - r.width - 8)),
      y: m.y + r.height > window.innerHeight - 8 ? Math.max(8, m.y - r.height) : m.y,
    };
    el.querySelector<HTMLElement>("button:not(:disabled)")?.focus();
  });

  function close() {
    menuState.current = null;
  }

  function run(item: MenuItem) {
    if (!("onclick" in item)) return;
    item.onclick();
    if (!item.keepOpen) close();
  }

  function onkeydown(e: KeyboardEvent) {
    if (!el) return;
    const buttons = [...el.querySelectorAll<HTMLButtonElement>("button:not(:disabled)")];
    const i = buttons.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === "Escape" || e.key === "Tab") {
      e.preventDefault();
      close();
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      buttons[(i + 1) % buttons.length]?.focus();
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      buttons[(i - 1 + buttons.length) % buttons.length]?.focus();
    }
  }
</script>

<svelte:window
  onmousedown={(e) => {
    if (menuState.current && el && !el.contains(e.target as Node)) close();
  }}
  onresize={close}
  onblur={close}
/>

{#if menuState.current}
  <div
    class="menu"
    role="menu"
    tabindex="-1"
    bind:this={el}
    style:left="{pos.x}px"
    style:top="{pos.y}px"
    {onkeydown}
  >
    {#each menuState.current.items as item, i (i)}
      {#if "separator" in item}
        <div class="sep" role="separator"></div>
      {:else if "header" in item}
        <div class="hdr">{item.header}</div>
      {:else}
        <button
          role={item.checked === undefined ? "menuitem" : "menuitemcheckbox"}
          aria-checked={item.checked}
          class:danger={item.danger}
          disabled={item.disabled}
          onclick={() => run(item)}
        >
          <span class="lead">
            {#if item.checked !== undefined}
              <span class="check" class:on={item.checked} style:--c={item.color}>
                {#if item.checked}<Icon name="check" size={12} />{/if}
              </span>
            {:else if item.icon}
              <Icon name={item.icon as IconName} size={15} />
            {/if}
          </span>
          <span class="grow ellipsis">{item.label}</span>
        </button>
      {/if}
    {/each}
  </div>
{/if}

<style>
  .menu {
    position: fixed;
    z-index: 300;
    min-width: 200px;
    max-width: 300px;
    max-height: 70vh;
    overflow: auto;
    background: var(--surface-2);
    border: 1px solid var(--border-strong);
    border-radius: var(--r);
    box-shadow: var(--shadow);
    padding: 0.3rem;
    outline: none;
  }
  button {
    display: flex;
    align-items: center;
    gap: 0.55rem;
    width: 100%;
    border: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: 0.87rem;
    padding: 0.42rem 0.55rem;
    border-radius: var(--r-sm);
    cursor: pointer;
    text-align: left;
  }
  button:hover,
  button:focus-visible {
    background: var(--surface-3);
    outline: none;
  }
  button:disabled {
    opacity: 0.45;
    cursor: default;
  }
  button.danger {
    color: var(--danger);
  }
  .lead {
    width: 16px;
    display: inline-flex;
    justify-content: center;
    color: var(--text-dim);
  }
  .check {
    width: 15px;
    height: 15px;
    border-radius: 4px;
    border: 2px solid var(--c, var(--border-strong));
    display: inline-grid;
    place-items: center;
    color: #fff;
  }
  .check.on {
    background: var(--c, var(--accent));
    border-color: var(--c, var(--accent));
  }
  .sep {
    height: 1px;
    background: var(--border);
    margin: 0.3rem 0.2rem;
  }
  .hdr {
    font-size: 0.7rem;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--text-faint);
    padding: 0.4rem 0.55rem 0.2rem;
    font-weight: 650;
  }
</style>
