<script lang="ts">
  import { api } from "$lib/api";
  import { attempt } from "$lib/gameActions";
  import { fmtDate, fmtPct, pct, platformInfo, relTime, sourceLabel } from "$lib/format";
  import { go } from "$lib/stores/router.svelte";
  import { settings } from "$lib/stores/settings.svelte";
  import { confirmDialog, notify } from "$lib/stores/ui.svelte";
  import type { Achievement, GameDetail, Settings } from "$lib/types";
  import EmptyState from "../../components/EmptyState.svelte";
  import Icon from "../../components/Icon.svelte";
  import PlatformBadge from "../../components/PlatformBadge.svelte";
  import ProgressBar from "../../components/ProgressBar.svelte";
  import AchievementEditor from "./AchievementEditor.svelte";
  import AchievementRow from "./AchievementRow.svelte";
  import NewSetModal from "./NewSetModal.svelte";
  import SuggestedLists from "./SuggestedLists.svelte";

  let { detail }: { detail: GameDetail } = $props();

  type Sort = Settings["ui"]["achievementSort"];
  const ui = $derived(settings.value.ui);

  let selectedId = $state<string | null>(null);
  let editMode = $state(false);
  let query = $state("");
  let filter = $state<"all" | "locked" | "unlocked">("all");
  let revealed = $state<Set<string>>(new Set());
  let showLockedAnyway = $state(false);
  let editor = $state<{ achievement: Achievement | null } | null>(null);
  let newSet = $state(false);
  let refreshing = $state(false);

  const current = $derived(
    detail.sets.find((s) => s.set.id === selectedId) ??
      detail.sets.find((s) => s.set.isPrimary) ??
      detail.sets[0] ??
      null,
  );

  const SORTS: { id: Sort; label: string }[] = [
    { id: "default", label: "Default order" },
    { id: "unlocked_first", label: "Recently unlocked first" },
    { id: "locked_last", label: "Locked last" },
    { id: "rarity", label: "Rarest first" },
    { id: "points", label: "Most points" },
    { id: "name", label: "Name" },
    { id: "unlock_date", label: "Unlock date" },
  ];

  const friendsByAch = $derived.by(() => {
    const m = new Map<string, { name: string; at: string }[]>();
    if (!current) return m;
    for (const f of detail.friends) {
      if (f.setId !== current.set.id) continue;
      for (const [aid, at] of f.unlocked) {
        const arr = m.get(aid) ?? [];
        arr.push({ name: f.name, at });
        m.set(aid, arr);
      }
    }
    return m;
  });

  function isSecret(a: Achievement) {
    return a.hidden && !a.unlockedAt && !ui.revealHidden && !revealed.has(a.id);
  }

  const stats = $derived.by(() => {
    const list = current?.achievements ?? [];
    const unlocked = list.filter((a) => a.unlockedAt);
    const rarest = unlocked
      .filter((a) => a.rarityPct != null)
      .sort((a, b) => (a.rarityPct ?? 100) - (b.rarityPct ?? 100))[0];
    return {
      total: list.length,
      unlocked: unlocked.length,
      points: unlocked.reduce((s, a) => s + (a.points ?? 0), 0),
      pointsTotal: list.reduce((s, a) => s + (a.points ?? 0), 0),
      rarest,
      locked: list.length - unlocked.length,
    };
  });

  const hideLocked = $derived(ui.lockedStyle === "hide" && filter !== "locked" && !showLockedAnyway);

  const visible = $derived.by(() => {
    const q = query.trim().toLowerCase();
    let list = (current?.achievements ?? []).filter((a) => {
      if (filter === "locked" && a.unlockedAt) return false;
      if (filter === "unlocked" && !a.unlockedAt) return false;
      if (hideLocked && !a.unlockedAt) return false;
      if (q) {
        if (isSecret(a)) return false;
        return a.name.toLowerCase().includes(q) || a.description.toLowerCase().includes(q);
      }
      return true;
    });
    const t = (a: Achievement) => (a.unlockedAt ? Date.parse(a.unlockedAt) : 0);
    const byOrder = (a: Achievement, b: Achievement) => a.sortOrder - b.sortOrder;
    const cmp: Record<Sort, (a: Achievement, b: Achievement) => number> = {
      default: byOrder,
      locked_last: (a, b) => Number(!a.unlockedAt) - Number(!b.unlockedAt) || byOrder(a, b),
      unlocked_first: (a, b) => Number(!a.unlockedAt) - Number(!b.unlockedAt) || t(b) - t(a) || byOrder(a, b),
      rarity: (a, b) => (a.rarityPct ?? 101) - (b.rarityPct ?? 101) || byOrder(a, b),
      points: (a, b) => (b.points ?? -1) - (a.points ?? -1) || byOrder(a, b),
      name: (a, b) => a.name.localeCompare(b.name),
      unlock_date: (a, b) => t(b) - t(a) || byOrder(a, b),
    };
    list = [...list].sort(cmp[ui.achievementSort] ?? byOrder);
    return list;
  });

  async function toggle(a: Achievement) {
    if (!current) return;
    if (a.unlockedAt) {
      const ok = await confirmDialog({
        title: "Relock achievement?",
        message: `"${a.name}" will be marked as locked again and its unlock date (${fmtDate(a.unlockedAt)}) is lost.`,
        confirmLabel: "Relock",
        danger: true,
      });
      if (!ok) return;
    }
    await attempt("Couldn't change unlock state", api.setUnlocked(current.set.id, a.id, !a.unlockedAt));
  }

  async function removeAch(a: Achievement) {
    if (!current) return;
    const ok = await confirmDialog({
      title: "Delete achievement?",
      message: `"${a.name}" and its unlock record will be deleted.${a.custom ? "" : " Refreshing the list from its source will bring it back."}`,
      confirmLabel: "Delete",
      danger: true,
    });
    if (ok) await attempt("Couldn't delete achievement", api.deleteAchievement(current.set.id, a.id));
  }

  async function makePrimary() {
    if (current && (await attempt("Couldn't change primary list", api.setPrimarySet(current.set.id)))) {
      notify.ok("Primary list changed", `${current.set.name} now counts toward progress.`);
    }
  }

  async function refresh() {
    if (!current) return;
    refreshing = true;
    if (await attempt("Refresh failed", api.refreshSet(current.set.id))) notify.ok("List refreshed", current.set.name);
    refreshing = false;
  }

  async function deleteSet() {
    if (!current) return;
    const ok = await confirmDialog({
      title: "Delete this list?",
      message: `"${current.set.name}" (${current.achievements.length} achievements) and all its unlock records will be deleted from ${detail.game.name}.`,
      confirmLabel: "Delete list",
      danger: true,
    });
    if (ok && (await attempt("Couldn't delete list", api.deleteSet(current.set.id)))) {
      selectedId = null;
      notify.ok("List deleted");
    }
  }

  const canRefresh = $derived(!!current && !!current.set.sourceRef && !["user", "pack"].includes(current.set.source));
</script>

{#if detail.sets.length === 0}
  <SuggestedLists game={detail.game} />
  <EmptyState
    icon="trophy"
    title="No achievement list yet"
    text="Find this game's list on Steam, Exophase (Xbox 360, PlayStation, GFWL…) or RetroAchievements — or build your own."
  >
    <button class="btn primary" onclick={() => go("/add", { q: detail.game.name, attach: detail.game.id })}>
      <Icon name="search" size={15} />Find achievement lists
    </button>
    <button class="btn" onclick={() => (newSet = true)}><Icon name="plus" size={15} />Create custom list</button>
  </EmptyState>
{:else if current}
  <div class="sets" role="tablist" aria-label="Achievement lists">
    {#each detail.sets as s (s.set.id)}
      {@const u = s.achievements.filter((a) => a.unlockedAt).length}
      <button
        role="tab"
        class="set-tab"
        aria-selected={s.set.id === current.set.id}
        onclick={() => (selectedId = s.set.id)}
        style:--pc={platformInfo(s.set.platform).color}
      >
        <span class="row0">
          <span class="nm ellipsis">{s.set.name}</span>
          {#if s.set.isPrimary}<span class="prim" title="Primary — counts toward progress"><Icon name="crown" size={12} /></span>{/if}
        </span>
        <span class="row0 sub">
          <PlatformBadge id={s.set.platform} />
          <span class="faint tiny">{u}/{s.achievements.length}</span>
        </span>
        <span class="mini-bar" style:width="{pct(u, s.achievements.length)}%"></span>
      </button>
    {/each}
    <button class="set-tab add" onclick={() => (newSet = true)} title="New custom list">
      <Icon name="plus" size={16} /><span class="small">Custom list</span>
    </button>
  </div>

  <div class="set-info card">
    <div class="si-main">
      <div class="row wrap" style="gap: 0.5rem">
        <h3>{current.set.name}</h3>
        {#if current.set.isPrimary}
          <span class="badge accent"><Icon name="crown" size={11} />Primary</span>
        {/if}
        <span class="badge">{sourceLabel(current.set.source)}</span>
        {#if current.set.sourceRef}<span class="mono faint tiny">{current.set.sourceRef}</span>{/if}
      </div>
      <div class="faint small">
        {#if current.set.fetchedAt}Fetched {relTime(current.set.fetchedAt)} ·{/if}
        {stats.unlocked} of {stats.total} unlocked
        {#if ui.showPoints && stats.pointsTotal}· {stats.points}/{stats.pointsTotal} G{/if}
        {#if stats.rarest}· rarest: <b class="muted">{stats.rarest.name}</b> ({fmtPct(stats.rarest.rarityPct)}){/if}
      </div>
      <ProgressBar value={pct(stats.unlocked, stats.total)} height={4} />
    </div>
    <div class="row si-actions">
      {#if !current.set.isPrimary}
        <button class="btn sm" onclick={makePrimary} title="Count this list toward the game's progress">
          <Icon name="crown" size={14} />Make primary
        </button>
      {/if}
      {#if canRefresh}
        <button class="btn sm" onclick={refresh} disabled={refreshing}>
          <Icon name="refresh" size={14} class={refreshing ? "spin" : ""} />Refresh
        </button>
      {/if}
      <button class="btn sm danger" onclick={deleteSet}><Icon name="trash" size={14} />Delete list</button>
    </div>
  </div>

  <div class="toolbar">
    <div class="search-box grow">
      <Icon name="search" size={15} />
      <input class="input" type="search" placeholder="Search achievements" aria-label="Search achievements" bind:value={query} />
    </div>
    <div class="segmented" role="group" aria-label="Show">
      <button aria-pressed={filter === "all"} onclick={() => (filter = "all")}>All <span class="faint">{stats.total}</span></button>
      <button aria-pressed={filter === "unlocked"} onclick={() => (filter = "unlocked")}>Unlocked <span class="faint">{stats.unlocked}</span></button>
      <button aria-pressed={filter === "locked"} onclick={() => (filter = "locked")}>Locked <span class="faint">{stats.locked}</span></button>
    </div>
    <select class="select" aria-label="Sort achievements" bind:value={ui.achievementSort}>
      {#each SORTS as s (s.id)}<option value={s.id}>{s.label}</option>{/each}
    </select>
    <button
      class="btn icon"
      class:active={ui.revealHidden}
      aria-pressed={ui.revealHidden}
      onclick={() => (ui.revealHidden = !ui.revealHidden)}
      title={ui.revealHidden ? "Secret achievements revealed" : "Reveal all secret achievements"}
      aria-label="Reveal secret achievements"
    >
      <Icon name={ui.revealHidden ? "eye" : "eye-off"} size={16} />
    </button>
    <button class="btn" class:active={editMode} aria-pressed={editMode} onclick={() => (editMode = !editMode)}>
      <Icon name="edit" size={15} />{editMode ? "Done editing" : "Edit"}
    </button>
    {#if editMode}
      <button class="btn primary" onclick={() => (editor = { achievement: null })}><Icon name="plus" size={15} />Add</button>
    {/if}
  </div>

  {#if hideLocked && stats.locked > 0}
    <div class="info-box">
      <Icon name="lock" size={16} />
      <span class="grow">{stats.locked} locked achievement{stats.locked === 1 ? " is" : "s are"} hidden by your appearance settings.</span>
      <button class="btn sm" onclick={() => (showLockedAnyway = true)}>Show anyway</button>
    </div>
  {/if}

  {#if visible.length === 0}
    <EmptyState
      compact
      icon={stats.total === 0 ? "trophy" : "search"}
      title={stats.total === 0 ? "This list is empty" : "Nothing matches"}
      text={stats.total === 0 ? "Add achievements in edit mode, or refresh the list from its source." : undefined}
    >
      {#if stats.total === 0}
        <button class="btn primary" onclick={() => { editMode = true; editor = { achievement: null }; }}>
          <Icon name="plus" size={15} />Add achievement
        </button>
      {/if}
    </EmptyState>
  {:else}
    <ul class="ach-list card">
      {#each visible as a (a.id)}
        <AchievementRow
          {a}
          secret={isSecret(a)}
          {editMode}
          friends={friendsByAch.get(a.id)}
          ontoggle={() => toggle(a)}
          onreveal={() => (revealed = new Set([...revealed, a.id]))}
          onedit={() => (editor = { achievement: a })}
          ondelete={() => removeAch(a)}
        />
      {/each}
    </ul>
  {/if}

  {#if detail.friends.length > 0}
    <div class="faint tiny friends-note">
      <Icon name="users" size={12} />
      Friend avatars show which of your approved friends have each achievement ({detail.friends.map((f) => f.name).join(", ")}).
    </div>
  {/if}
{/if}

{#if editor && current}
  <AchievementEditor setId={current.set.id} achievement={editor.achievement} onclose={() => (editor = null)} />
{/if}

{#if newSet}
  <NewSetModal
    gameId={detail.game.id}
    onclose={() => (newSet = false)}
    oncreated={(id) => {
      selectedId = id;
      editMode = true;
    }}
  />
{/if}

<style>
  .sets {
    display: flex;
    gap: 0.5rem;
    overflow-x: auto;
    padding-bottom: 0.2rem;
  }
  .set-tab {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    min-width: 10rem;
    max-width: 16rem;
    padding: 0.55rem 0.75rem 0.65rem;
    border-radius: var(--r);
    border: 1px solid var(--border);
    background: var(--surface);
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
    overflow: hidden;
    transition: border-color 0.15s, background 0.15s;
  }
  .set-tab:hover {
    background: var(--surface-2);
  }
  .set-tab[aria-selected="true"] {
    border-color: var(--accent);
    background: var(--accent-softer);
  }
  .set-tab.add {
    min-width: auto;
    flex-direction: row;
    align-items: center;
    justify-content: center;
    color: var(--text-dim);
    border-style: dashed;
  }
  .row0 {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    min-width: 0;
  }
  .nm {
    font-weight: 600;
    font-size: 0.88rem;
  }
  .prim {
    color: var(--gold);
    display: inline-flex;
  }
  .mini-bar {
    position: absolute;
    left: 0;
    bottom: 0;
    height: 3px;
    background: var(--pc);
    opacity: 0.8;
  }
  .set-info {
    display: flex;
    gap: 1rem;
    align-items: center;
    padding: 0.9rem 1rem;
  }
  .si-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }
  .si-actions {
    gap: 0.4rem;
    flex-wrap: wrap;
    justify-content: flex-end;
  }
  .ach-list {
    list-style: none;
    margin: 0;
    padding: 0;
    overflow: hidden;
  }
  .friends-note {
    display: flex;
    align-items: center;
    gap: 0.35rem;
  }
</style>
