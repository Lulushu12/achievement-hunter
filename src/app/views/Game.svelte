<script lang="ts">
  import { untrack } from "svelte";
  import { api } from "$lib/api";
  import { errMsg } from "$lib/format";
  import { live } from "$lib/stores/live.svelte";
  import { route } from "$lib/stores/router.svelte";
  import type { GameDetail } from "$lib/types";
  import EmptyState from "../components/EmptyState.svelte";
  import ErrorBox from "../components/ErrorBox.svelte";
  import Icon from "../components/Icon.svelte";
  import AchievementsPanel from "./game/AchievementsPanel.svelte";
  import GameHeader from "./game/GameHeader.svelte";
  import GameSettings from "./game/GameSettings.svelte";
  import RulesEditor from "./game/RulesEditor.svelte";

  let { id }: { id: string } = $props();

  type Tab = "achievements" | "settings" | "rules";
  let detail = $state<GameDetail | null>(null);
  let error = $state<string | null>(null);
  let loading = $state(true);
  let tab = $state<Tab>((route.query.get("tab") as Tab) || "achievements");

  async function load() {
    try {
      detail = await api.getGame(id);
      error = null;
    } catch (e) {
      error = errMsg(e);
    }
    loading = false;
  }

  $effect(() => {
    void live.libraryVersion;
    untrack(load);
  });

  const TABS: { id: Tab; label: string; icon: "trophy" | "sliders" | "code" }[] = [
    { id: "achievements", label: "Achievements", icon: "trophy" },
    { id: "settings", label: "Game settings", icon: "sliders" },
    { id: "rules", label: "Detection rules", icon: "code" },
  ];
</script>

{#if loading && !detail}
  <div class="page">
    <div class="row" style="gap: 1.2rem">
      <div class="skeleton" style="width: 120px; height: 170px"></div>
      <div class="stack grow">
        <div class="skeleton" style="height: 2rem; width: 45%"></div>
        <div class="skeleton" style="height: 1rem; width: 30%"></div>
        <div class="skeleton" style="height: 0.6rem; width: 60%"></div>
      </div>
    </div>
    {#each Array(6) as _, i (i)}<div class="skeleton" style="height: 64px"></div>{/each}
  </div>
{:else if !detail}
  <div class="page">
    <a class="back" href="#/library"><Icon name="chevron-left" size={16} />Library</a>
    <ErrorBox error={error ?? "Game not found"} onretry={load} />
    <EmptyState icon="gamepad" title="Couldn't open this game" text="It may have been deleted, or the backend isn't ready yet.">
      <a class="btn" href="#/library">Back to library</a>
    </EmptyState>
  </div>
{:else}
  <GameHeader {detail} />
  <div class="page body">
    {#if error}<ErrorBox error={"Refresh failed: " + error} onretry={load} />{/if}
    <div class="tabs" role="tablist" aria-label="Game sections">
      {#each TABS as t (t.id)}
        <button role="tab" aria-selected={tab === t.id} class:active={tab === t.id} onclick={() => (tab = t.id)}>
          <Icon name={t.icon} size={15} />{t.label}
        </button>
      {/each}
    </div>
    {#if tab === "achievements"}
      <AchievementsPanel {detail} />
    {:else if tab === "settings"}
      <GameSettings {detail} />
    {:else}
      <RulesEditor game={detail.game} />
    {/if}
  </div>
{/if}

<style>
  .back {
    display: inline-flex;
    align-items: center;
    gap: 0.2rem;
    color: var(--text-dim);
    font-size: 0.88rem;
  }
  .body {
    padding-top: 0.6rem;
  }
  .tabs {
    display: flex;
    gap: 0.25rem;
    border-bottom: 1px solid var(--border);
  }
  .tabs button {
    display: inline-flex;
    align-items: center;
    gap: 0.45rem;
    border: 0;
    background: none;
    color: var(--text-dim);
    font: inherit;
    font-size: 0.9rem;
    font-weight: 550;
    padding: 0.65rem 0.9rem;
    cursor: pointer;
    border-bottom: 2px solid transparent;
    margin-bottom: -1px;
  }
  .tabs button:hover {
    color: var(--text);
  }
  .tabs button.active {
    color: var(--text);
    border-bottom-color: var(--accent);
  }
</style>
