<script lang="ts">
  // The overlay window page: receives toasts from the backend, shows them one at a time and
  // reports `overlay:idle` so the backend can unmap the (click-through) window.
  import { onMount } from "svelte";
  import { emit, listen } from "@tauri-apps/api/event";
  import type { NotificationTheme, OverlayInfo, UnlockEvent } from "$lib/types";
  import Toast from "./Toast.svelte";
  import { playSound } from "./sound";

  interface ShowPayload {
    seq: number;
    theme: NotificationTheme;
    event?: UnlockEvent;
    info?: OverlayInfo;
  }
  interface Item {
    id: number;
    event?: UnlockEvent;
    info?: OverlayInfo;
    completion?: boolean;
  }

  const EXIT_MS = 400;

  let theme = $state<NotificationTheme | null>(null);
  let current = $state<Item | null>(null);
  let leaving = $state(false);
  const queue: Item[] = [];
  let nextId = 1;
  let lastSeq = 0;
  let running = false;

  const sleep = (ms: number) => new Promise<void>((r) => window.setTimeout(r, Math.max(0, ms)));

  function soundTier(item: Item): string {
    if (!item.event) return "info";
    if (item.completion) return "completion";
    return item.event.rarityTier === "unknown" ? "common" : item.event.rarityTier;
  }

  async function run() {
    if (running) return;
    running = true;
    try {
      while (queue.length && theme) {
        const item = queue.shift()!;
        leaving = false;
        current = item;
        playSound($state.snapshot(theme) as NotificationTheme, soundTier(item)).catch(() => {});
        await sleep(theme.durationMs || 5000);
        const animated = theme.animation !== "none";
        leaving = true;
        if (animated) await sleep(EXIT_MS);
        current = null;
        leaving = false;
        if (queue.length) await sleep(theme.queueGapMs ?? 600);
      }
    } finally {
      running = false;
      current = null;
    }
    await emit("overlay:idle", { seq: lastSeq });
  }

  function enqueue(p: ShowPayload) {
    theme = p.theme;
    lastSeq = Math.max(lastSeq, p.seq);
    if (p.event) {
      const withCompletion = p.event.isCompletion && p.theme.completionToast;
      queue.push({ id: nextId++, event: p.event, completion: false });
      if (withCompletion) queue.push({ id: nextId++, event: p.event, completion: true });
    } else if (p.info) {
      queue.push({ id: nextId++, info: p.info });
    }
    void run();
  }

  onMount(() => {
    const unlisteners = [
      listen<ShowPayload>("overlay:show", (e) => enqueue(e.payload)),
      listen<NotificationTheme>("overlay:theme", (e) => (theme = e.payload)),
    ];
    Promise.all(unlisteners).then(() => emit("overlay:ready"));
    return () => unlisteners.forEach((u) => u.then((f) => f()));
  });
</script>

<div class="stage">
  {#if current && theme}
    {#key current.id}
      <Toast
        event={current.event}
        info={current.info}
        completion={current.completion}
        {theme}
        animate={true}
        {leaving}
      />
    {/key}
  {/if}
</div>

<style>
  :global(html),
  :global(body) {
    margin: 0;
    width: 100%;
    height: 100%;
    background: transparent;
    overflow: hidden;
  }
  :global(#overlay) {
    width: 100%;
    height: 100%;
  }
  /* The native window is sized to the toast plus PAD (src-tauri/src/overlay/window.rs) on
     every side, so centering the toast keeps its glow/slide room even. */
  .stage {
    width: 100%;
    height: 100%;
    display: grid;
    place-items: center;
    pointer-events: none;
  }
</style>
