<script lang="ts">
  import { confirmState } from "$lib/stores/ui.svelte";
  import Modal from "./Modal.svelte";

  function done(ok: boolean) {
    const c = confirmState.current;
    confirmState.current = null;
    c?.resolve(ok);
  }
</script>

{#if confirmState.current}
  {@const c = confirmState.current}
  <Modal title={c.title} size="sm" onclose={() => done(false)}>
    <p class="msg">{c.message}</p>
    {@render c.detail?.()}
    {#snippet footer()}
      <button class="btn ghost" onclick={() => done(false)} data-autofocus={c.danger ? "" : undefined}>Cancel</button>
      <button class="btn {c.danger ? 'danger solid' : 'primary'}" onclick={() => done(true)} data-autofocus={c.danger ? undefined : ""}>
        {c.confirmLabel ?? "Confirm"}
      </button>
    {/snippet}
  </Modal>
{/if}

<style>
  .msg {
    color: var(--text-dim);
    white-space: pre-wrap;
  }
</style>
