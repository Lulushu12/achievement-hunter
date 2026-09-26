<script lang="ts">
  import Icon from "./Icon.svelte";

  let { error, onretry }: { error: string | null | undefined; onretry?: () => void } = $props();
</script>

{#if error}
  <div class="error-box" role="alert">
    <Icon name="alert" />
    <div class="grow">{error}</div>
    {#if onretry}<button class="btn sm" onclick={onretry}><Icon name="refresh" size={14} />Retry</button>{/if}
  </div>
{/if}
