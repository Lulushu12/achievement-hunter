<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "$lib/api";
  import { copyText, errMsg } from "$lib/format";
  import { notify } from "$lib/stores/ui.svelte";
  import ErrorBox from "../../components/ErrorBox.svelte";
  import Icon from "../../components/Icon.svelte";

  let paths = $state<Record<string, string> | null>(null);
  let error = $state<string | null>(null);

  const LABELS: Record<string, string> = {
    root: "Data folder (database & settings)",
    packs: "Achievement packs",
    rules: "Detection rules",
    images: "Cached images",
    sounds: "Notification sounds",
    profile: "Your profile & keys",
  };

  async function load() {
    try {
      paths = await api.dataPaths();
      error = null;
    } catch (e) {
      error = errMsg(e);
    }
  }
  onMount(load);

  async function reveal(p: string) {
    try {
      await api.openExternal(p);
    } catch (e) {
      notify.error("Couldn't open the folder", errMsg(e));
    }
  }

  async function copy(p: string) {
    if (await copyText(p)) notify.ok("Path copied");
  }
</script>

<ErrorBox {error} onretry={load} />
<section class="card">
  <div class="card-title"><Icon name="folder" size={16} />Folders</div>
  {#if !paths}
    {#if !error}{#each Array(4) as _, i (i)}<div class="skeleton" style="height: 2.2rem; margin-bottom: 0.4rem"></div>{/each}{/if}
  {:else}
    <table class="table">
      <tbody>
        {#each Object.entries(paths) as [k, p] (k)}
          <tr>
            <td class="lbl">{LABELS[k] ?? k}</td>
            <td class="mono path">{p}</td>
            <td class="act">
              <button class="btn ghost icon sm" onclick={() => reveal(p)} aria-label="Open {k} folder" title="Open folder"><Icon name="folder" size={14} /></button>
              <button class="btn ghost icon sm" onclick={() => copy(p)} aria-label="Copy {k} path" title="Copy path"><Icon name="copy" size={14} /></button>
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
</section>
<div class="info-box">
  <Icon name="info" size={16} />
  <span>
    Back up the data folder to keep your unlock history. Rule files in the rules folder can be edited with any text
    editor — they're reloaded automatically when saved from the app.
  </span>
</div>

<style>
  .lbl {
    font-weight: 550;
    white-space: nowrap;
    width: 1%;
  }
  .path {
    word-break: break-all;
    color: var(--text-dim);
  }
  .act {
    width: 1%;
  }
</style>
