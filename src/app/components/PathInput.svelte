<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { errMsg } from "$lib/format";
  import { notify } from "$lib/stores/ui.svelte";
  import Icon from "./Icon.svelte";

  let {
    value = $bindable<string | null>(null),
    directory = true,
    placeholder = "Not set",
    label,
    filters,
    onchange,
  }: {
    value?: string | null;
    directory?: boolean;
    placeholder?: string;
    label?: string;
    filters?: { name: string; extensions: string[] }[];
    onchange?: (v: string | null) => void;
  } = $props();

  async function pick() {
    try {
      const r = await open({ directory, multiple: false, defaultPath: value ?? undefined, filters });
      if (typeof r === "string") {
        value = r;
        onchange?.(r);
      }
    } catch (e) {
      notify.error("Couldn't open the picker", errMsg(e));
    }
  }
</script>

<div class="path-input">
  <input
    class="input mono"
    aria-label={label}
    {placeholder}
    value={value ?? ""}
    onchange={(e) => {
      const v = e.currentTarget.value.trim();
      value = v || null;
      onchange?.(value);
    }}
  />
  <button type="button" class="btn" onclick={pick} title="Browse…">
    <Icon name={directory ? "folder" : "file"} size={15} />Browse
  </button>
  {#if value}
    <button
      type="button"
      class="btn ghost icon"
      onclick={() => {
        value = null;
        onchange?.(null);
      }}
      aria-label="Clear"
    >
      <Icon name="x" size={15} />
    </button>
  {/if}
</div>

<style>
  .path-input {
    display: flex;
    gap: 0.35rem;
    min-width: 0;
    width: 100%;
  }
  .path-input .input {
    flex: 1;
    min-width: 10rem;
  }
</style>
