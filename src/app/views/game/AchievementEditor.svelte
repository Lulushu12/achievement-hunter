<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, img } from "$lib/api";
  import { errMsg } from "$lib/format";
  import { run } from "$lib/gameActions";
  import { notify } from "$lib/stores/ui.svelte";
  import type { Achievement } from "$lib/types";
  import Icon from "../../components/Icon.svelte";
  import Modal from "../../components/Modal.svelte";
  import Toggle from "../../components/Toggle.svelte";

  let {
    setId,
    achievement = null,
    onclose,
    onsaved,
  }: { setId: string; achievement?: Achievement | null; onclose: () => void; onsaved?: () => void } = $props();

  // svelte-ignore state_referenced_locally
  const a = achievement;
  let name = $state(a?.name ?? "");
  let description = $state(a?.description ?? "");
  let points = $state<number | null>(a?.points ?? null);
  let rarityPct = $state<number | null>(a?.rarityPct ?? null);
  let hidden = $state(a?.hidden ?? false);
  let icon = $state<string | null>(a?.icon ?? null);
  let iconLocked = $state<string | null>(a?.iconLocked ?? null);
  let busy = $state(false);

  const IMAGE_FILTERS = [{ name: "Images", extensions: ["png", "jpg", "jpeg", "webp", "gif", "bmp", "ico", "svg"] }];

  async function pick(which: "icon" | "locked") {
    try {
      const r = await open({ multiple: false, directory: false, filters: IMAGE_FILTERS });
      if (typeof r !== "string") return;
      const cached = await api.importImage(r);
      if (which === "icon") icon = cached;
      else iconLocked = cached;
    } catch (e) {
      notify.error("Couldn't use that image", errMsg(e));
    }
  }

  async function submit(e?: Event) {
    e?.preventDefault();
    if (!name.trim()) return;
    busy = true;
    const id = await run(
      "Couldn't save achievement",
      api.saveAchievement(setId, {
        id: a?.id ?? null,
        name: name.trim(),
        description: description.trim(),
        icon,
        iconLocked,
        points: points == null || Number.isNaN(points) ? null : Math.round(points),
        rarityPct: rarityPct == null || Number.isNaN(rarityPct) ? null : rarityPct,
        hidden,
      }),
    );
    busy = false;
    if (id !== undefined) {
      notify.ok(a ? "Achievement updated" : "Achievement added", name.trim());
      onsaved?.();
      onclose();
    }
  }
</script>

{#snippet iconField(label: string, value: string | null, which: "icon" | "locked", clear: () => void)}
  <div class="field">
    <span>{label}</span>
    <div class="icon-field">
      <div class="preview">
        {#if value}<img src={img(value)} alt="" />{:else}<Icon name="image" size={20} />{/if}
      </div>
      <div class="stack0">
        <div class="row" style="gap: 0.35rem">
          <button type="button" class="btn sm" onclick={() => pick(which)}><Icon name="folder" size={14} />Choose…</button>
          {#if value}<button type="button" class="btn ghost sm" onclick={clear}>Remove</button>{/if}
        </div>
        {#if value}<span class="mono faint tiny ellipsis" title={value}>{value}</span>{/if}
      </div>
    </div>
  </div>
{/snippet}

<Modal title={a ? "Edit achievement" : "New achievement"} subtitle={a && !a.custom ? "Editing a fetched achievement turns it into a custom one." : undefined} {onclose}>
  <form class="stack" onsubmit={submit}>
    <label class="field">
      <span>Name</span>
      <input class="input" bind:value={name} required data-autofocus placeholder="e.g. Speed Demon" />
    </label>
    <label class="field">
      <span>Description</span>
      <textarea class="textarea" rows="2" bind:value={description} placeholder="How to unlock it"></textarea>
    </label>
    <div class="row wrap" style="gap: 1rem">
      <label class="field">
        <span>Points (G)</span>
        <input class="input" type="number" min="0" step="5" bind:value={points} />
      </label>
      <label class="field">
        <span>Rarity %</span>
        <input class="input" type="number" min="0" max="100" step="0.1" bind:value={rarityPct} />
      </label>
      <div class="field">
        <span>Secret</span>
        <div class="row" style="height: var(--ctl-h)"><Toggle bind:checked={hidden} label="Secret achievement" /></div>
      </div>
    </div>
    <div class="row wrap" style="gap: 1.2rem; align-items: flex-start">
      {@render iconField("Icon", icon, "icon", () => (icon = null))}
      {@render iconField("Locked icon (optional)", iconLocked, "locked", () => (iconLocked = null))}
    </div>
    <button type="submit" hidden aria-hidden="true"></button>
  </form>
  {#snippet footer()}
    <button class="btn ghost" onclick={onclose}>Cancel</button>
    <button class="btn primary" disabled={!name.trim() || busy} onclick={() => submit()}>{a ? "Save" : "Add achievement"}</button>
  {/snippet}
</Modal>

<style>
  .icon-field {
    display: flex;
    gap: 0.6rem;
    align-items: center;
  }
  .preview {
    width: 56px;
    height: 56px;
    border-radius: 8px;
    background: var(--surface-3);
    display: grid;
    place-items: center;
    color: var(--text-faint);
    overflow: hidden;
    flex: none;
  }
  .preview img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .stack0 {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    max-width: 14rem;
    min-width: 0;
  }
</style>
