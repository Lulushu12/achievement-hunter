<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { errMsg } from "$lib/format";
  import { notify } from "$lib/stores/ui.svelte";
  import Icon from "./Icon.svelte";

  let {
    paths = $bindable<string[]>([]),
    emptyText = "None added",
    label = "folder",
  }: { paths?: string[]; emptyText?: string; label?: string } = $props();

  let manual = $state("");

  function add(p: string) {
    const v = p.trim();
    if (v && !paths.includes(v)) paths = [...paths, v];
  }

  async function pick() {
    try {
      const r = await open({ directory: true, multiple: true });
      const list = Array.isArray(r) ? r : typeof r === "string" ? [r] : [];
      list.forEach(add);
    } catch (e) {
      notify.error("Couldn't open the folder picker", errMsg(e));
    }
  }
</script>

<div class="plist">
  {#if paths.length === 0}
    <div class="empty faint small">{emptyText}</div>
  {:else}
    <ul>
      {#each paths as p (p)}
        <li>
          <Icon name="folder" size={14} />
          <span class="mono grow ellipsis" title={p}>{p}</span>
          <button class="btn ghost icon sm" onclick={() => (paths = paths.filter((x) => x !== p))} aria-label="Remove {p}">
            <Icon name="trash" size={14} />
          </button>
        </li>
      {/each}
    </ul>
  {/if}
  <div class="add">
    <input
      class="input mono grow"
      placeholder="/path/to/{label}"
      aria-label="Add {label} path"
      bind:value={manual}
      onkeydown={(e) => {
        if (e.key === "Enter") {
          add(manual);
          manual = "";
        }
      }}
    />
    <button class="btn" onclick={pick}><Icon name="folder" size={15} />Add folder…</button>
  </div>
</div>

<style>
  .plist {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    width: 100%;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    background: var(--bg-elev);
  }
  li {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.3rem 0.3rem 0.3rem 0.6rem;
    border-bottom: 1px solid var(--border);
    color: var(--text-dim);
  }
  li:last-child {
    border-bottom: 0;
  }
  li .mono {
    color: var(--text);
  }
  .empty {
    padding: 0.4rem 0;
  }
  .add {
    display: flex;
    gap: 0.4rem;
  }
</style>
