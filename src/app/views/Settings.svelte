<script lang="ts">
  import { route } from "$lib/stores/router.svelte";
  import { settings } from "$lib/stores/settings.svelte";
  import { confirmDialog, notify } from "$lib/stores/ui.svelte";
  import type { Settings as S } from "$lib/types";
  import Icon, { type IconName } from "../components/Icon.svelte";
  import Appearance from "./settings/Appearance.svelte";
  import Data from "./settings/Data.svelte";
  import Detection from "./settings/Detection.svelte";
  import General from "./settings/General.svelte";
  import Notifications from "./settings/Notifications.svelte";
  import Sharing from "./settings/Sharing.svelte";
  import Sources from "./settings/Sources.svelte";

  const SECTIONS: { id: string; label: string; icon: IconName; key: keyof S | null; desc: string }[] = [
    { id: "general", label: "General", icon: "settings", key: "general", desc: "Startup, tray and library behaviour." },
    { id: "appearance", label: "Appearance", icon: "palette", key: "ui", desc: "Theme, colours, density and how achievements are shown." },
    { id: "notifications", label: "Notifications", icon: "bell", key: "notification", desc: "Design the in-game unlock toast — every pixel is yours." },
    { id: "detection", label: "Detection", icon: "zap", key: "detection", desc: "How unlocks and running games are detected." },
    { id: "sources", label: "Sources", icon: "database", key: "sources", desc: "Where achievement lists are fetched from." },
    { id: "sharing", label: "Sharing", icon: "share", key: "sharing", desc: "Your profile and the folder you share with friends." },
    { id: "data", label: "Data", icon: "folder", key: null, desc: "Where Achievement Hunter keeps its files." },
  ];

  const current = $derived(SECTIONS.find((s) => s.id === route.parts[1]) ?? SECTIONS[0]);

  async function reset() {
    const key = current.key;
    if (!key) return;
    const ok = await confirmDialog({
      title: `Reset ${current.label} settings?`,
      message: `Every option on the ${current.label} page goes back to its default value.`,
      confirmLabel: "Reset",
      danger: true,
    });
    if (!ok) return;
    await settings.resetSection(key);
    notify.ok(`${current.label} reset to defaults`);
  }

  const statusText = $derived(
    {
      idle: "All changes saved",
      pending: "Unsaved changes…",
      saving: "Saving…",
      saved: "Saved",
      error: "Save failed",
    }[settings.status],
  );
</script>

<div class="settings">
  <nav class="subnav" aria-label="Settings sections">
    <h1>Settings</h1>
    {#each SECTIONS as s (s.id)}
      <a href="#/settings/{s.id}" class:active={current.id === s.id} aria-current={current.id === s.id ? "page" : undefined}>
        <Icon name={s.icon} size={16} />{s.label}
      </a>
    {/each}
  </nav>
  <div class="content">
    <header class="sec-head">
      <div class="grow">
        <h2>{current.label}</h2>
        <p class="muted small">{current.desc}</p>
      </div>
      <span class="status {settings.status}" role="status" aria-live="polite" title={settings.saveError ?? ""}>
        {#if settings.status === "saving" || settings.status === "pending"}
          <Icon name="refresh" size={13} class="spin" />
        {:else if settings.status === "error"}
          <Icon name="alert" size={13} />
        {:else}
          <Icon name="check" size={13} />
        {/if}
        {statusText}
      </span>
      {#if current.key}
        <button class="btn ghost sm" onclick={reset}><Icon name="rewind" size={13} />Reset to defaults</button>
      {/if}
    </header>
    {#if settings.status === "error" && settings.saveError}
      <div class="error-box" role="alert"><Icon name="alert" /><div class="grow">Settings couldn't be saved: {settings.saveError}</div></div>
    {/if}
    {#key current.id}
      <div class="sec-body">
        {#if current.id === "general"}<General />
        {:else if current.id === "appearance"}<Appearance />
        {:else if current.id === "notifications"}<Notifications />
        {:else if current.id === "detection"}<Detection />
        {:else if current.id === "sources"}<Sources />
        {:else if current.id === "sharing"}<Sharing />
        {:else}<Data />{/if}
      </div>
    {/key}
  </div>
</div>

<style>
  .settings {
    display: flex;
    min-height: 100%;
    max-width: 1500px;
    margin: 0 auto;
  }
  .subnav {
    width: 200px;
    flex: none;
    padding: calc(var(--pad) * 1.6) 0.8rem;
    display: flex;
    flex-direction: column;
    gap: 2px;
    position: sticky;
    top: 0;
    align-self: flex-start;
  }
  .subnav h1 {
    font-size: 1.3rem;
    padding: 0 0.6rem 0.8rem;
  }
  .subnav a {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    padding: 0.5rem 0.65rem;
    border-radius: var(--r-sm);
    color: var(--text-dim);
    font-size: 0.9rem;
    font-weight: 550;
  }
  .subnav a:hover {
    background: var(--surface-2);
    color: var(--text);
    text-decoration: none;
  }
  .subnav a.active {
    background: var(--surface-2);
    color: var(--text);
  }
  .subnav a.active :global(.icon) {
    color: var(--accent-strong);
  }
  .content {
    flex: 1;
    min-width: 0;
    padding: calc(var(--pad) * 1.6) calc(var(--pad) * 2) 3rem calc(var(--pad) * 0.8);
    display: flex;
    flex-direction: column;
    gap: var(--gap);
  }
  .sec-head {
    display: flex;
    align-items: center;
    gap: 0.8rem;
    flex-wrap: wrap;
    padding-bottom: 0.6rem;
  }
  .sec-head h2 {
    font-size: 1.4rem;
  }
  .status {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    font-size: 0.78rem;
    color: var(--text-faint);
    transition: color 0.2s;
  }
  .status.saved {
    color: var(--success);
  }
  .status.error {
    color: var(--danger);
  }
  .sec-body {
    display: flex;
    flex-direction: column;
    gap: calc(var(--gap) * 1.4);
  }
  @media (max-width: 900px) {
    .subnav {
      width: 150px;
    }
  }
</style>
