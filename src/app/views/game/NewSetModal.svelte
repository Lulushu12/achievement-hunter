<script lang="ts">
  import { api } from "$lib/api";
  import { PLATFORMS } from "$lib/format";
  import { run } from "$lib/gameActions";
  import Modal from "../../components/Modal.svelte";

  let {
    gameId,
    onclose,
    oncreated,
  }: { gameId: string; onclose: () => void; oncreated: (setId: string) => void } = $props();

  let name = $state("Custom");
  let platform = $state("custom");
  let busy = $state(false);

  async function create(e?: Event) {
    e?.preventDefault();
    if (!name.trim()) return;
    busy = true;
    const id = await run("Couldn't create the list", api.createSet(gameId, name.trim(), platform));
    busy = false;
    if (id) {
      oncreated(id);
      onclose();
    }
  }
</script>

<Modal title="New custom achievement list" size="sm" {onclose}>
  <form class="stack" onsubmit={create}>
    <p class="muted small">
      Build your own list — for games without official achievements, personal challenges, or to recreate a list by hand.
    </p>
    <label class="field">
      <span>List name</span>
      <input class="input" bind:value={name} data-autofocus />
    </label>
    <label class="field">
      <span>Platform</span>
      <select class="select" bind:value={platform}>
        <option value="custom">Custom</option>
        {#each PLATFORMS as p (p.id)}<option value={p.id}>{p.label}</option>{/each}
      </select>
    </label>
    <button type="submit" hidden aria-hidden="true"></button>
  </form>
  {#snippet footer()}
    <button class="btn ghost" onclick={onclose}>Cancel</button>
    <button class="btn primary" disabled={busy || !name.trim()} onclick={() => create()}>Create list</button>
  {/snippet}
</Modal>
