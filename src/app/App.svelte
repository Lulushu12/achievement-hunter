<script lang="ts">
  import { onMount } from "svelte";
  import { live } from "$lib/stores/live.svelte";
  import { route } from "$lib/stores/router.svelte";
  import { settings } from "$lib/stores/settings.svelte";
  import ConfirmHost from "./components/ConfirmHost.svelte";
  import Icon from "./components/Icon.svelte";
  import MenuHost from "./components/MenuHost.svelte";
  import Sidebar from "./components/Sidebar.svelte";
  import ToastHost from "./components/ToastHost.svelte";
  import Activity from "./views/Activity.svelte";
  import Add from "./views/Add.svelte";
  import Discover from "./views/Discover.svelte";
  import Friends from "./views/Friends.svelte";
  import Game from "./views/Game.svelte";
  import Library from "./views/Library.svelte";
  import Settings from "./views/Settings.svelte";

  let systemDark = $state(window.matchMedia?.("(prefers-color-scheme: dark)").matches ?? true);
  let main = $state<HTMLElement>();
  let customStyle: HTMLStyleElement | undefined;

  onMount(() => {
    settings.init();
    live.start();
    const mq = window.matchMedia?.("(prefers-color-scheme: dark)");
    const onChange = (e: MediaQueryListEvent) => (systemDark = e.matches);
    mq?.addEventListener("change", onChange);
    return () => mq?.removeEventListener("change", onChange);
  });

  $effect(() => {
    const json = JSON.stringify(settings.value);
    if (settings.loaded) settings.changed(json);
  });

  $effect(() => {
    const ui = settings.value.ui;
    const root = document.documentElement;
    const theme = ui.theme === "system" ? (systemDark ? "dark" : "light") : ui.theme;
    root.dataset.theme = theme;
    root.dataset.density = ui.density;
    root.dataset.lockedStyle = ui.lockedStyle;
    root.style.setProperty("--accent", ui.accent || "#e94560");
    root.style.setProperty("--accent-text", readableOn(ui.accent));
    root.style.setProperty("--font-scale", String(ui.fontScale || 1));
  });

  $effect(() => {
    const css = settings.value.ui.customCss;
    if (!customStyle) {
      customStyle = document.createElement("style");
      customStyle.id = "user-custom-css";
      document.head.appendChild(customStyle);
    }
    customStyle.textContent = css ?? "";
  });

  $effect(() => {
    void route.path;
    main?.scrollTo({ top: 0 });
  });

  function readableOn(hex: string): string {
    const m = /^#?([0-9a-f]{6})$/i.exec(hex ?? "");
    if (!m) return "#fff";
    const n = parseInt(m[1], 16);
    const [r, g, b] = [(n >> 16) & 255, (n >> 8) & 255, n & 255];
    return 0.299 * r + 0.587 * g + 0.114 * b > 170 ? "#111" : "#fff";
  }

  const view = $derived(route.parts[0] ?? "library");
</script>

<div class="shell">
  <Sidebar />
  <main bind:this={main}>
    {#if settings.loadError}
      <div class="banner">
        <Icon name="alert" size={16} />
        <span>Couldn't reach the backend for settings — showing defaults. <span class="faint">{settings.loadError}</span></span>
      </div>
    {/if}
    {#if !settings.loaded}
      <div class="page">
        <div class="skeleton" style="height: 2rem; width: 30%"></div>
        <div class="skeleton" style="height: 14rem"></div>
      </div>
    {:else if view === "game" && route.parts[1]}
      {#key route.parts[1]}
        <Game id={decodeURIComponent(route.parts[1])} />
      {/key}
    {:else if view === "add"}
      {#key route.query.toString()}
        <Add />
      {/key}
    {:else if view === "discover"}
      <Discover />
    {:else if view === "activity"}
      <Activity />
    {:else if view === "friends"}
      <Friends />
    {:else if view === "settings"}
      <Settings />
    {:else}
      <Library />
    {/if}
  </main>
</div>

<ToastHost />
<ConfirmHost />
<MenuHost />

<style>
  .shell {
    display: flex;
    height: 100vh;
    min-height: 520px;
  }
  main {
    flex: 1;
    min-width: 0;
    overflow-y: auto;
    overflow-x: hidden;
    position: relative;
  }
  .banner {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.5rem 1rem;
    background: color-mix(in srgb, var(--warn) 14%, transparent);
    border-bottom: 1px solid color-mix(in srgb, var(--warn) 30%, transparent);
    font-size: 0.85rem;
    color: var(--text);
  }
  .banner :global(.icon) {
    color: var(--warn);
  }
</style>
