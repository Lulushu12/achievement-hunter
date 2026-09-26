<script lang="ts">
  import type { Snippet } from "svelte";
  import { fade, scale } from "svelte/transition";
  import Icon from "./Icon.svelte";

  let {
    open = $bindable(true),
    title,
    subtitle,
    size = "md",
    onclose,
    children,
    footer,
    header,
  }: {
    open?: boolean;
    title: string;
    subtitle?: string;
    size?: "sm" | "md" | "lg" | "xl";
    onclose?: () => void;
    children?: Snippet;
    footer?: Snippet;
    header?: Snippet;
  } = $props();

  let dialog = $state<HTMLDivElement>();
  const titleId = `modal-${Math.random().toString(36).slice(2, 8)}`;

  function close() {
    open = false;
    onclose?.();
  }

  const FOCUSABLE =
    'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

  $effect(() => {
    if (!open || !dialog) return;
    const prev = document.activeElement as HTMLElement | null;
    const el = dialog;
    requestAnimationFrame(() => {
      const auto = el.querySelector<HTMLElement>("[data-autofocus]");
      const body = el.querySelector<HTMLElement>(".modal-body " + FOCUSABLE.split(",").join(", .modal-body "));
      (auto ?? body ?? el).focus();
    });
    return () => prev?.focus?.();
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.stopPropagation();
      close();
    } else if (e.key === "Tab" && dialog) {
      const items = [...dialog.querySelectorAll<HTMLElement>(FOCUSABLE)].filter((n) => n.offsetParent !== null);
      if (items.length === 0) return;
      const first = items[0];
      const last = items[items.length - 1];
      if (e.shiftKey && document.activeElement === first) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && document.activeElement === last) {
        e.preventDefault();
        first.focus();
      }
    }
  }
</script>

{#if open}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="backdrop"
    transition:fade={{ duration: 120 }}
    onmousedown={(e) => {
      if (e.target === e.currentTarget) close();
    }}
  >
    <div
      class="modal {size}"
      role="dialog"
      aria-modal="true"
      aria-labelledby={titleId}
      tabindex="-1"
      bind:this={dialog}
      {onkeydown}
      transition:scale={{ start: 0.96, duration: 140 }}
    >
      <header>
        <div class="grow">
          <h2 id={titleId}>{title}</h2>
          {#if subtitle}<div class="muted small">{subtitle}</div>{/if}
        </div>
        {@render header?.()}
        <button class="btn ghost icon sm" onclick={close} aria-label="Close"><Icon name="x" /></button>
      </header>
      <div class="modal-body">{@render children?.()}</div>
      {#if footer}
        <footer>{@render footer()}</footer>
      {/if}
    </div>
  </div>
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: var(--overlay);
    backdrop-filter: blur(3px);
    display: grid;
    place-items: center;
    z-index: 100;
    padding: 1.5rem;
  }
  .modal {
    background: var(--surface);
    border: 1px solid var(--border-strong);
    border-radius: var(--r-lg);
    box-shadow: var(--shadow);
    width: 100%;
    max-height: calc(100vh - 3rem);
    display: flex;
    flex-direction: column;
    outline: none;
  }
  .sm {
    max-width: 420px;
  }
  .md {
    max-width: 560px;
  }
  .lg {
    max-width: 780px;
  }
  .xl {
    max-width: 1040px;
  }
  header {
    display: flex;
    align-items: flex-start;
    gap: 0.75rem;
    padding: 1rem 1.1rem 0.6rem 1.25rem;
  }
  h2 {
    font-size: 1.1rem;
  }
  .modal-body {
    padding: 0.4rem 1.25rem 1.1rem;
    overflow: auto;
    flex: 1;
    min-height: 0;
  }
  footer {
    display: flex;
    gap: 0.5rem;
    justify-content: flex-end;
    align-items: center;
    flex-wrap: wrap;
    padding: 0.8rem 1.25rem;
    border-top: 1px solid var(--border);
    background: var(--bg-elev);
    border-radius: 0 0 var(--r-lg) var(--r-lg);
  }
</style>
