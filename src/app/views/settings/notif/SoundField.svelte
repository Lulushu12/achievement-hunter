<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { api } from "$lib/api";
  import { errMsg } from "$lib/format";
  import { notify } from "$lib/stores/ui.svelte";
  import Icon from "../../../components/Icon.svelte";

  let {
    value = $bindable<string | null>(null),
    fallback = "Built-in sound",
    ontest,
  }: { value?: string | null; fallback?: string; ontest: () => void } = $props();

  let busy = $state(false);

  async function choose() {
    try {
      const path = await open({
        multiple: false,
        directory: false,
        filters: [{ name: "Audio", extensions: ["wav", "ogg", "mp3", "flac", "m4a", "opus", "webm"] }],
      });
      if (typeof path !== "string") return;
      busy = true;
      value = await api.importSound(path);
    } catch (e) {
      notify.error("Couldn't import the sound", errMsg(e));
    }
    busy = false;
  }

  const fileName = $derived(value ? value.split(/[\\/]/).pop() : null);
</script>

<div class="sound">
  <span class="name" title={value ?? ""}>
    <Icon name="volume" size={14} />
    {#if fileName}<span class="mono ellipsis">{fileName}</span>{:else}<span class="faint">{fallback}</span>{/if}
  </span>
  <button type="button" class="btn sm" onclick={choose} disabled={busy}><Icon name="folder" size={13} />Choose…</button>
  {#if value}
    <button type="button" class="btn ghost icon sm" onclick={() => (value = null)} aria-label="Use built-in sound" title="Use built-in sound">
      <Icon name="x" size={13} />
    </button>
  {/if}
  <button type="button" class="btn ghost icon sm" onclick={ontest} aria-label="Play sound" title="Play"><Icon name="play" size={13} /></button>
</div>

<style>
  .sound {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    min-width: 0;
  }
  .name {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    font-size: 0.83rem;
    min-width: 0;
    max-width: 14rem;
    color: var(--text-dim);
  }
</style>
