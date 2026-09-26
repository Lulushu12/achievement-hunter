<script lang="ts">
  import { flip } from "svelte/animate";
  import { fly } from "svelte/transition";
  import { dismissToast, toasts } from "$lib/stores/ui.svelte";
  import Icon, { type IconName } from "./Icon.svelte";

  const ICON: Record<string, IconName> = { info: "info", success: "check", error: "alert", unlock: "trophy" };
</script>

<div class="host" aria-live="polite">
  {#each toasts as t (t.id)}
    <div class="toast {t.kind}" animate:flip={{ duration: 180 }} transition:fly={{ x: 40, duration: 200 }}>
      {#if t.icon}
        <img class="thumb" src={t.icon} alt="" />
      {:else}
        <span class="ic"><Icon name={ICON[t.kind]} /></span>
      {/if}
      <div class="grow">
        {#if t.kind === "unlock"}<div class="kicker">Achievement unlocked</div>{/if}
        {#if t.href}
          <a class="title" href={t.href} onclick={() => dismissToast(t.id)}>{t.title}</a>
        {:else}
          <div class="title">{t.title}</div>
        {/if}
        {#if t.body}<div class="body">{t.body}</div>{/if}
      </div>
      <button class="btn ghost icon sm" onclick={() => dismissToast(t.id)} aria-label="Dismiss">
        <Icon name="x" size={14} />
      </button>
    </div>
  {/each}
</div>

<style>
  .host {
    position: fixed;
    right: 1rem;
    bottom: 1rem;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    z-index: 200;
    width: min(360px, calc(100vw - 2rem));
    pointer-events: none;
  }
  .toast {
    pointer-events: auto;
    display: flex;
    align-items: flex-start;
    gap: 0.7rem;
    padding: 0.7rem 0.6rem 0.7rem 0.8rem;
    background: var(--surface-2);
    border: 1px solid var(--border-strong);
    border-left: 3px solid var(--text-faint);
    border-radius: var(--r);
    box-shadow: var(--shadow);
  }
  .toast.success {
    border-left-color: var(--success);
  }
  .toast.error {
    border-left-color: var(--danger);
  }
  .toast.unlock {
    border-left-color: var(--accent);
  }
  .ic {
    color: var(--text-dim);
    margin-top: 0.1rem;
  }
  .success .ic {
    color: var(--success);
  }
  .error .ic {
    color: var(--danger);
  }
  .unlock .ic {
    color: var(--gold);
  }
  .thumb {
    width: 40px;
    height: 40px;
    border-radius: 6px;
    object-fit: cover;
  }
  .kicker {
    font-size: 0.7rem;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--accent-strong);
    font-weight: 700;
  }
  .title {
    font-weight: 600;
    font-size: 0.9rem;
    color: var(--text);
    display: block;
  }
  .body {
    font-size: 0.83rem;
    color: var(--text-dim);
    word-break: break-word;
    white-space: pre-wrap;
  }
</style>
