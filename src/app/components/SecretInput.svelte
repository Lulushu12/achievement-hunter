<script lang="ts">
  import Icon from "./Icon.svelte";

  let {
    value = $bindable(""),
    placeholder = "",
    id,
    label,
  }: { value?: string; placeholder?: string; id?: string; label?: string } = $props();
  let shown = $state(false);
</script>

<div class="secret">
  <input
    class="input mono"
    type={shown ? "text" : "password"}
    {id}
    aria-label={label}
    autocomplete="off"
    spellcheck="false"
    {placeholder}
    bind:value
  />
  <button type="button" class="btn ghost icon sm" onclick={() => (shown = !shown)} aria-label={shown ? "Hide" : "Show"}>
    <Icon name={shown ? "eye-off" : "eye"} size={15} />
  </button>
</div>

<style>
  .secret {
    position: relative;
    display: flex;
    align-items: center;
    min-width: 16rem;
  }
  .secret input {
    width: 100%;
    padding-right: 2.4rem;
  }
  .secret .btn {
    position: absolute;
    right: 0.2rem;
  }
</style>
