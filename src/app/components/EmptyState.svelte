<script lang="ts">
  import type { Snippet } from "svelte";
  import Icon, { type IconName } from "./Icon.svelte";

  let {
    icon = "sparkle",
    title,
    text,
    children,
    compact = false,
  }: { icon?: IconName; title: string; text?: string; children?: Snippet; compact?: boolean } = $props();
</script>

<div class="empty" class:compact>
  <div class="badge-ic"><Icon name={icon} size={compact ? 22 : 30} /></div>
  <h3>{title}</h3>
  {#if text}<p class="muted">{text}</p>{/if}
  {#if children}<div class="actions">{@render children()}</div>{/if}
</div>

<style>
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 0.6rem;
    padding: 3.5rem 1.5rem;
    border: 1px dashed var(--border-strong);
    border-radius: var(--r-lg);
    background: var(--bg-elev);
  }
  .empty.compact {
    padding: 1.6rem 1rem;
  }
  .badge-ic {
    width: 64px;
    height: 64px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: var(--accent-soft);
    color: var(--accent-strong);
    margin-bottom: 0.3rem;
  }
  .compact .badge-ic {
    width: 44px;
    height: 44px;
  }
  h3 {
    font-size: 1.1rem;
  }
  p {
    max-width: 460px;
    font-size: 0.9rem;
  }
  .actions {
    display: flex;
    gap: 0.5rem;
    flex-wrap: wrap;
    justify-content: center;
    margin-top: 0.5rem;
  }
</style>
