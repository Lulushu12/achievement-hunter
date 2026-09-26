<script lang="ts">
  import { api } from "$lib/api";
  import { attempt, run } from "$lib/gameActions";
  import { live } from "$lib/stores/live.svelte";
  import { confirmDialog, notify } from "$lib/stores/ui.svelte";
  import type { Collection } from "$lib/types";
  import ColorInput from "../../components/ColorInput.svelte";
  import Modal from "../../components/Modal.svelte";

  let {
    collection = null,
    addGameId = null,
    onclose,
  }: { collection?: Collection | null; addGameId?: string | null; onclose: () => void } = $props();

  const SWATCHES = ["#e94560", "#f2994a", "#f2c94c", "#27ae60", "#2d9cdb", "#6c5ce7", "#bb6bd9", "#8a8f98"];

  // svelte-ignore state_referenced_locally
  let name = $state(collection?.name ?? "");
  // svelte-ignore state_referenced_locally
  let color = $state(collection?.color ?? SWATCHES[(live.collections.length * 3) % SWATCHES.length]);
  let busy = $state(false);

  async function save(e?: Event) {
    e?.preventDefault();
    if (!name.trim()) return;
    busy = true;
    const id = await run(
      "Couldn't save collection",
      api.saveCollection({
        id: collection?.id ?? 0,
        name: name.trim(),
        color,
        icon: collection?.icon ?? null,
        sortOrder: collection?.sortOrder ?? live.collections.length,
      }),
    );
    if (id != null && addGameId) await run("Couldn't add game", api.setGameCollection(addGameId, id, true));
    busy = false;
    if (id != null) {
      live.refreshGames();
      onclose();
    }
  }

  async function remove() {
    if (!collection) return;
    const ok = await confirmDialog({
      title: "Delete collection?",
      message: `"${collection.name}" will be removed. Games in it stay in your library.`,
      confirmLabel: "Delete",
      danger: true,
    });
    if (!ok) return;
    if (await attempt("Couldn't delete collection", api.deleteCollection(collection.id))) {
      live.refreshGames();
      notify.ok("Collection deleted");
      onclose();
    }
  }
</script>

<Modal title={collection ? "Edit collection" : "New collection"} size="sm" {onclose}>
  <form class="stack" onsubmit={save}>
    <label class="field">
      <span>Name</span>
      <input class="input" bind:value={name} placeholder="e.g. Racing, Backlog, 100% hunt" data-autofocus />
    </label>
    <div class="field">
      <span>Colour</span>
      <ColorInput bind:value={color} label="Collection colour" swatches={SWATCHES} />
    </div>
    <button type="submit" hidden aria-hidden="true"></button>
  </form>
  {#snippet footer()}
    {#if collection}
      <button class="btn danger" onclick={remove}>Delete</button>
      <span class="spacer"></span>
    {/if}
    <button class="btn ghost" onclick={onclose}>Cancel</button>
    <button class="btn primary" disabled={!name.trim() || busy} onclick={() => save()}>
      {collection ? "Save" : "Create"}
    </button>
  {/snippet}
</Modal>
