<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { api, events, on } from "$lib/api";
  import { copyText, dayKey, dayLabel, errMsg, fmtDateTime, fmtPct, fmtTime, pct, tierColor, tierFor } from "$lib/format";
  import { live } from "$lib/stores/live.svelte";
  import { gameHref } from "$lib/stores/router.svelte";
  import { settings } from "$lib/stores/settings.svelte";
  import { notify } from "$lib/stores/ui.svelte";
  import type { ActivityEntry, RecentUnlock, Stats } from "$lib/types";
  import AchIcon from "../components/AchIcon.svelte";
  import EmptyState from "../components/EmptyState.svelte";
  import ErrorBox from "../components/ErrorBox.svelte";
  import Heatmap from "../components/Heatmap.svelte";
  import Icon from "../components/Icon.svelte";

  let stats = $state<Stats | null>(null);
  let recent = $state<RecentUnlock[]>([]);
  let log = $state<ActivityEntry[]>([]);
  let error = $state<string | null>(null);
  let logError = $state<string | null>(null);
  let loaded = $state(false);

  let levelFilter = $state<"all" | "info" | "warn" | "error">("all");
  let areaFilter = $state("all");
  let logQuery = $state("");
  let paused = $state(false);
  let recentLimit = $state(60);

  async function loadStats() {
    try {
      [stats, recent] = await Promise.all([api.getStats(), api.recentUnlocks(recentLimit)]);
      error = null;
    } catch (e) {
      error = errMsg(e);
    }
    loaded = true;
  }

  async function loadLog() {
    try {
      log = await api.activityLog(500);
      logError = null;
    } catch (e) {
      logError = errMsg(e);
    }
  }

  $effect(() => {
    void live.libraryVersion;
    untrack(loadStats);
  });

  loadLog();
  let unlisten: (() => void) | undefined;
  let liveId = -1;
  on<ActivityEntry>(events.activity, (e) => {
    if (paused) return;
    log = [{ ...e, id: e.id || liveId-- }, ...log].slice(0, 1000);
  })
    .then((u) => (unlisten = u))
    .catch(() => {});
  onDestroy(() => unlisten?.());

  const theme = $derived(settings.value.notification);

  const days = $derived.by(() => {
    const m = new Map<string, RecentUnlock[]>();
    for (const r of recent) {
      const k = dayKey(r.achievement.unlockedAt ?? "");
      const arr = m.get(k) ?? [];
      arr.push(r);
      m.set(k, arr);
    }
    return [...m.entries()];
  });

  const areas = $derived([...new Set(log.map((l) => l.area))].sort());
  const filteredLog = $derived.by(() => {
    const q = logQuery.trim().toLowerCase();
    return log.filter(
      (l) =>
        (levelFilter === "all" || l.level === levelFilter) &&
        (areaFilter === "all" || l.area === areaFilter) &&
        (!q || l.message.toLowerCase().includes(q)),
    );
  });
  const levelCounts = $derived({
    warn: log.filter((l) => l.level === "warn").length,
    error: log.filter((l) => l.level === "error").length,
  });

  async function copyLog() {
    const txt = filteredLog.map((l) => `${l.ts} [${l.level}] ${l.area}: ${l.message}`).join("\n");
    if (await copyText(txt)) notify.ok("Log copied", `${filteredLog.length} lines`);
    else notify.error("Couldn't copy to clipboard");
  }
</script>

<div class="page">
  <div class="page-header">
    <div class="grow">
      <h1>Activity</h1>
      <div class="sub">Your unlock history, stats and what the detectors are doing.</div>
    </div>
  </div>

  <ErrorBox {error} onretry={loadStats} />

  <div class="stats">
    {#if !stats}
      {#each Array(5) as _, i (i)}<div class="skeleton" style="height: 84px"></div>{/each}
    {:else}
      <div class="stat card">
        <span class="k"><Icon name="gamepad" size={14} />Games</span>
        <span class="v">{stats.games}</span>
        <span class="s">{stats.completedGames} completed</span>
      </div>
      <div class="stat card">
        <span class="k"><Icon name="trophy" size={14} />Unlocked</span>
        <span class="v">{stats.unlocked.toLocaleString()}</span>
        <span class="s">of {stats.achievements.toLocaleString()} · {pct(stats.unlocked, stats.achievements)}%</span>
      </div>
      <div class="stat card">
        <span class="k"><Icon name="zap" size={14} />Points</span>
        <span class="v">{stats.points.toLocaleString()}<small>G</small></span>
        <span class="s">Gamerscore-style total</span>
      </div>
      <div class="stat card">
        <span class="k"><Icon name="crown" size={14} />Completed</span>
        <span class="v">{stats.completedGames}</span>
        <span class="s">{pct(stats.completedGames, stats.games)}% of your games</span>
      </div>
      <div class="stat card rarest">
        <span class="k"><Icon name="sparkle" size={14} />Rarest unlock</span>
        {#if stats.rarest}
          <a class="rare-link" href={gameHref(stats.rarest.gameId)}>
            <AchIcon icon={stats.rarest.achievement.icon} size={38} />
            <span class="stack0">
              <span class="ellipsis nm">{stats.rarest.achievement.name}</span>
              <span class="tiny faint ellipsis">
                {stats.rarest.gameName} ·
                <b style:color={tierColor(tierFor(stats.rarest.achievement.rarityPct, theme), theme)}>{fmtPct(stats.rarest.achievement.rarityPct)}</b>
              </span>
            </span>
          </a>
        {:else}
          <span class="s">Nothing with rarity data yet</span>
        {/if}
      </div>
    {/if}
  </div>

  <div class="card">
    <div class="card-title"><Icon name="activity" size={16} />Unlocks in the last year</div>
    {#if stats}<Heatmap perDay={stats.perDay} />{:else}<div class="skeleton" style="height: 130px"></div>{/if}
  </div>

  <div class="cols">
    <section class="card timeline">
      <div class="card-title"><Icon name="clock" size={16} />Recent unlocks</div>
      {#if !loaded}
        {#each Array(5) as _, i (i)}<div class="skeleton" style="height: 48px; margin-bottom: 0.5rem"></div>{/each}
      {:else if recent.length === 0}
        <EmptyState compact icon="trophy" title="No unlocks yet" text="Unlocks from Steam, emulators, rules or manual toggles show up here." />
      {:else}
        {#each days as [day, items] (day)}
          <h4 class="day">{dayLabel(day)} <span class="faint">· {items.length}</span></h4>
          <ul class="tl">
            {#each items as r, i (r.setId + r.achievement.id + i)}
              <li>
                <span class="time">{fmtTime(r.achievement.unlockedAt)}</span>
                <AchIcon icon={r.achievement.icon} size={40} />
                <div class="grow stack0">
                  <span class="nm ellipsis">{r.achievement.name}</span>
                  <a class="tiny g ellipsis" href={gameHref(r.gameId)}>{r.gameName}</a>
                </div>
                {#if r.achievement.rarityPct != null && settings.value.ui.showRarity}
                  <span class="tiny rar" style:color={tierColor(tierFor(r.achievement.rarityPct, theme), theme)}>{fmtPct(r.achievement.rarityPct)}</span>
                {/if}
              </li>
            {/each}
          </ul>
        {/each}
        {#if recent.length >= recentLimit}
          <button class="btn ghost sm more" onclick={() => { recentLimit += 100; loadStats(); }}>Load more</button>
        {/if}
      {/if}
    </section>

    <section class="card logcard">
      <div class="card-title">
        <Icon name="terminal" size={16} />Activity log
        <span class="spacer"></span>
        <button class="btn ghost sm" class:active={paused} onclick={() => (paused = !paused)} aria-pressed={paused}>
          <Icon name={paused ? "play" : "clock"} size={13} />{paused ? "Paused" : "Live"}
        </button>
        <button class="btn ghost icon sm" onclick={loadLog} aria-label="Reload log" title="Reload"><Icon name="refresh" size={14} /></button>
        <button class="btn ghost icon sm" onclick={copyLog} aria-label="Copy log" title="Copy"><Icon name="copy" size={14} /></button>
      </div>
      <div class="toolbar logbar">
        <div class="segmented" role="group" aria-label="Level">
          <button aria-pressed={levelFilter === "all"} onclick={() => (levelFilter = "all")}>All</button>
          <button aria-pressed={levelFilter === "info"} onclick={() => (levelFilter = "info")}>Info</button>
          <button aria-pressed={levelFilter === "warn"} onclick={() => (levelFilter = "warn")}>
            Warn{#if levelCounts.warn}<span class="lc warn">{levelCounts.warn}</span>{/if}
          </button>
          <button aria-pressed={levelFilter === "error"} onclick={() => (levelFilter = "error")}>
            Error{#if levelCounts.error}<span class="lc err">{levelCounts.error}</span>{/if}
          </button>
        </div>
        <select class="select" bind:value={areaFilter} aria-label="Area">
          <option value="all">All areas</option>
          {#each areas as a (a)}<option value={a}>{a}</option>{/each}
        </select>
        <input class="input grow" type="search" placeholder="Filter messages" aria-label="Filter log messages" bind:value={logQuery} />
      </div>
      <ErrorBox error={logError} onretry={loadLog} />
      {#if filteredLog.length === 0}
        <p class="faint small empty-log">{log.length ? "No entries match these filters." : "The log is empty."}</p>
      {:else}
        <ol class="log" aria-live="off">
          {#each filteredLog.slice(0, 400) as l (l.id)}
            <li class="lv-{l.level}">
              <span class="ts" title={fmtDateTime(l.ts)}>{fmtTime(l.ts)}</span>
              <span class="lvl">{l.level}</span>
              <button class="area" onclick={() => (areaFilter = l.area)} title="Only show {l.area}">{l.area}</button>
              <span class="msg">{l.message}</span>
            </li>
          {/each}
        </ol>
      {/if}
    </section>
  </div>
</div>

<style>
  .stats {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    gap: var(--gap);
  }
  @media (max-width: 1100px) {
    .stats {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
  }
  .stat {
    display: flex;
    flex-direction: column;
    gap: 0.1rem;
    padding: 0.9rem 1rem;
    min-width: 0;
  }
  .k {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    font-size: 0.72rem;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--text-faint);
    font-weight: 650;
  }
  .v {
    font-size: 1.7rem;
    font-weight: 750;
    font-variant-numeric: tabular-nums;
    line-height: 1.2;
  }
  .v small {
    font-size: 0.9rem;
    color: var(--text-faint);
    margin-left: 2px;
  }
  .s {
    font-size: 0.8rem;
    color: var(--text-dim);
  }
  .rare-link {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    color: var(--text);
    margin-top: 0.3rem;
    min-width: 0;
  }
  .stack0 {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .nm {
    font-weight: 600;
    font-size: 0.88rem;
  }
  .cols {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.3fr);
    gap: calc(var(--gap) * 1.4);
    align-items: start;
  }
  @media (max-width: 1050px) {
    .cols {
      grid-template-columns: 1fr;
    }
  }
  .day {
    font-size: 0.78rem;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--text-dim);
    margin: 0.8rem 0 0.4rem;
  }
  .day:first-of-type {
    margin-top: 0;
  }
  .tl {
    list-style: none;
    margin: 0;
    padding: 0 0 0 0.2rem;
    border-left: 2px solid var(--border);
    margin-left: 4.3rem;
  }
  .tl li {
    display: flex;
    align-items: center;
    gap: 0.7rem;
    padding: 0.4rem 0 0.4rem 0.7rem;
    position: relative;
  }
  .tl li::before {
    content: "";
    position: absolute;
    left: -0.42rem;
    top: 50%;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--accent);
    transform: translate(-50%, -50%);
    margin-left: -1px;
  }
  .time {
    position: absolute;
    left: -4.6rem;
    width: 3.7rem;
    white-space: nowrap;
    text-align: right;
    font-size: 0.7rem;
    color: var(--text-faint);
    font-variant-numeric: tabular-nums;
  }
  .g {
    color: var(--text-dim);
  }
  .rar {
    font-weight: 650;
  }
  .more {
    margin-top: 0.6rem;
  }
  .logbar {
    margin-bottom: 0.6rem;
  }
  .lc {
    font-size: 0.68rem;
    padding: 0 0.3rem;
    border-radius: 999px;
    margin-left: 0.25rem;
  }
  .lc.warn {
    background: color-mix(in srgb, var(--warn) 25%, transparent);
    color: var(--warn);
  }
  .lc.err {
    background: color-mix(in srgb, var(--danger) 25%, transparent);
    color: var(--danger);
  }
  .log {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 560px;
    overflow: auto;
    font-family: var(--mono);
    font-size: 0.76rem;
    background: var(--bg-elev);
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
  }
  .log li {
    display: flex;
    gap: 0.6rem;
    padding: 0.3rem 0.6rem;
    border-bottom: 1px solid var(--border);
    align-items: baseline;
  }
  .log li:last-child {
    border-bottom: 0;
  }
  .ts {
    color: var(--text-faint);
    flex: none;
  }
  .lvl {
    flex: none;
    width: 2.8rem;
    text-transform: uppercase;
    font-weight: 700;
    color: var(--text-faint);
  }
  .lv-warn .lvl {
    color: var(--warn);
  }
  .lv-error .lvl {
    color: var(--danger);
  }
  .lv-error {
    background: color-mix(in srgb, var(--danger) 6%, transparent);
  }
  .area {
    flex: none;
    border: 0;
    background: var(--surface-3);
    color: var(--text-dim);
    font: inherit;
    padding: 0 0.35rem;
    border-radius: 3px;
    cursor: pointer;
  }
  .area:hover {
    color: var(--text);
  }
  .msg {
    white-space: pre-wrap;
    word-break: break-word;
    color: var(--text);
  }
  .empty-log {
    padding: 1rem 0;
  }
</style>
