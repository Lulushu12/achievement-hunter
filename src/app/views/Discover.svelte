<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "$lib/api";
  import { attempt } from "$lib/gameActions";
  import { errMsg, runnerLabel } from "$lib/format";
  import { live } from "$lib/stores/live.svelte";
  import { gameHref } from "$lib/stores/router.svelte";
  import { settings } from "$lib/stores/settings.svelte";
  import { confirmDialog, notify } from "$lib/stores/ui.svelte";
  import type { DiscoveredGame } from "$lib/types";
  import EmptyState from "../components/EmptyState.svelte";
  import ErrorBox from "../components/ErrorBox.svelte";
  import Icon from "../components/Icon.svelte";

  let showDismissed = $state(false);
  let showAdded = $state(false);
  let scanning = $state(false);
  let error = $state<string | null>(null);
  let loaded = $state(false);
  let busyKeys = $state<Set<string>>(new Set());
  let bulk = $state<{ done: number; total: number } | null>(null);

  onMount(async () => {
    try {
      live.discovered = await api.listDiscovered();
      error = null;
    } catch (e) {
      error = errMsg(e);
    }
    loaded = true;
  });

  const shown = $derived(
    live.discovered.filter((d) => (showDismissed || !d.dismissed) && (showAdded || !d.gameId)),
  );

  const RUNNER_ORDER = ["steam", "lutris", "heroic", "wine"];
  const groups = $derived.by(() => {
    const m = new Map<string, DiscoveredGame[]>();
    for (const d of shown) {
      const arr = m.get(d.runner) ?? [];
      arr.push(d);
      m.set(d.runner, arr);
    }
    const rank = (r: string) => RUNNER_ORDER.indexOf(r) + 1 || 50;
    return [...m.entries()]
      .sort((a, b) => rank(a[0]) - rank(b[0]) || a[0].localeCompare(b[0]))
      .map(([runner, items]) => ({
        runner,
        items: [...items].sort(
          (a, b) => Number(b.hasLocalAchievements) - Number(a.hasLocalAchievements) || a.name.localeCompare(b.name),
        ),
      }));
  });

  const counts = $derived({
    fresh: live.discovered.filter((d) => !d.dismissed && !d.gameId).length,
    withAch: live.discovered.filter((d) => !d.dismissed && !d.gameId && d.hasLocalAchievements).length,
    dismissed: live.discovered.filter((d) => d.dismissed).length,
    added: live.discovered.filter((d) => d.gameId).length,
  });

  async function scan() {
    scanning = true;
    try {
      live.discovered = await api.scanNow();
      error = null;
      notify.ok("Scan finished", `${counts.fresh} new game${counts.fresh === 1 ? "" : "s"} waiting.`);
    } catch (e) {
      error = errMsg(e);
    }
    scanning = false;
  }

  function setBusy(key: string, on: boolean) {
    const s = new Set(busyKeys);
    if (on) s.add(key);
    else s.delete(key);
    busyKeys = s;
  }

  async function accept(d: DiscoveredGame, quiet = false): Promise<boolean> {
    setBusy(d.key, true);
    try {
      const gid = await api.acceptDiscovered(d.key);
      d.gameId = gid;
      if (!quiet) notify.ok("Added to library", d.name);
      return true;
    } catch (e) {
      notify.error(`Couldn't add ${d.name}`, errMsg(e));
      return false;
    } finally {
      setBusy(d.key, false);
    }
  }

  async function dismiss(d: DiscoveredGame, dismissed: boolean) {
    setBusy(d.key, true);
    if (await attempt("Couldn't update", api.dismissDiscovered(d.key, dismissed))) d.dismissed = dismissed;
    setBusy(d.key, false);
  }

  async function addAllWithAchievements() {
    const list = live.discovered.filter((d) => !d.dismissed && !d.gameId && d.hasLocalAchievements);
    if (list.length === 0) return;
    const ok = await confirmDialog({
      title: `Add ${list.length} game${list.length === 1 ? "" : "s"}?`,
      message: "Every discovered game with local achievement data will be added to your library, and its lists fetched.",
      confirmLabel: "Add all",
    });
    if (!ok) return;
    bulk = { done: 0, total: list.length };
    let added = 0;
    for (const d of list) {
      if (await accept(d, true)) added++;
      bulk = { done: bulk.done + 1, total: list.length };
    }
    bulk = null;
    notify.ok(`Added ${added} game${added === 1 ? "" : "s"}`);
  }

  const RUNNER_HINT: Record<string, string> = {
    steam: "Steam library folders, including Proton games",
    lutris: "Games configured in Lutris",
    heroic: "Epic / GOG / Amazon games from Heroic",
    wine: "Programs found inside Wine prefixes",
  };
</script>

<div class="page">
  <div class="page-header">
    <div class="grow">
      <h1>Discover</h1>
      <div class="sub">Games found on this PC. Add the ones you want to track.</div>
    </div>
    <button class="btn" onclick={scan} disabled={scanning}>
      <Icon name="refresh" size={15} class={scanning ? "spin" : ""} />{scanning ? "Scanning…" : "Scan now"}
    </button>
    <button class="btn primary" onclick={addAllWithAchievements} disabled={counts.withAch === 0 || !!bulk}>
      <Icon name="trophy" size={15} />
      {bulk ? `Adding ${bulk.done}/${bulk.total}…` : `Add all with achievements${counts.withAch ? ` (${counts.withAch})` : ""}`}
    </button>
  </div>

  <div class="toolbar">
    <span class="muted small">{counts.fresh} new · {counts.added} in library · {counts.dismissed} dismissed</span>
    <span class="spacer"></span>
    <label class="row small muted chk"><input type="checkbox" bind:checked={showAdded} />Show already added</label>
    <label class="row small muted chk"><input type="checkbox" bind:checked={showDismissed} />Show dismissed</label>
    <a class="btn ghost sm" href="#/settings/detection"><Icon name="sliders" size={14} />Scan settings</a>
  </div>

  <ErrorBox {error} onretry={scan} />

  {#if !loaded}
    <div class="stack">{#each Array(4) as _, i (i)}<div class="skeleton" style="height: 74px"></div>{/each}</div>
  {:else if shown.length === 0}
    <EmptyState
      icon="inbox"
      title={live.discovered.length ? "All caught up" : "Nothing discovered yet"}
      text={live.discovered.length
        ? "Every discovered game has been added or dismissed. New installs show up here automatically."
        : `Run a scan to look for games in Steam, Lutris, Heroic and Wine prefixes. Enabled runners: ${Object.entries(settings.value.detection.runners).filter(([, v]) => v).map(([k]) => runnerLabel(k)).join(", ") || "none"}.`}
    >
      <button class="btn primary" onclick={scan} disabled={scanning}><Icon name="refresh" size={15} class={scanning ? "spin" : ""} />Scan now</button>
      <a class="btn" href="#/add"><Icon name="search" size={15} />Search lists manually</a>
    </EmptyState>
  {:else}
    {#each groups as g (g.runner)}
      <section class="stack grp">
        <div class="grp-h">
          <h2>{runnerLabel(g.runner)}</h2>
          <span class="badge">{g.items.length}</span>
          {#if RUNNER_HINT[g.runner]}<span class="faint small">{RUNNER_HINT[g.runner]}</span>{/if}
        </div>
        <ul class="card list">
          {#each g.items as d (d.key)}
            <li class:dismissed={d.dismissed}>
              <div class="grow main">
                <div class="row0">
                  <span class="nm">{d.name}</span>
                  {#if d.hasLocalAchievements}
                    <span class="badge success" title="Achievement data found on disk (Steam cache or emulator files)">
                      <Icon name="trophy" size={11} />Local achievements
                    </span>
                  {/if}
                  {#if d.steamAppid}<span class="badge">appid {d.steamAppid}</span>{/if}
                  {#if d.dismissed}<span class="badge warn">Dismissed</span>{/if}
                </div>
                <div class="paths">
                  {#if d.installPath}<span class="mono ellipsis" title={d.installPath}><Icon name="folder" size={11} /> {d.installPath}</span>{/if}
                  {#if d.prefixPath}<span class="mono ellipsis" title={d.prefixPath}><Icon name="layers" size={11} /> {d.prefixPath}</span>{/if}
                  {#if d.exeNames.length}<span class="mono ellipsis"><Icon name="terminal" size={11} /> {d.exeNames.join(", ")}</span>{/if}
                  {#if !d.installPath && !d.prefixPath && !d.exeNames.length}<span class="mono faint">{d.key}</span>{/if}
                </div>
              </div>
              <div class="acts">
                {#if d.gameId}
                  <a class="btn sm" href={gameHref(d.gameId)}><Icon name="check" size={14} />In library</a>
                {:else}
                  {#if d.dismissed}
                    <button class="btn ghost sm" onclick={() => dismiss(d, false)} disabled={busyKeys.has(d.key)}>Undismiss</button>
                  {:else}
                    <button class="btn ghost sm" onclick={() => dismiss(d, true)} disabled={busyKeys.has(d.key)}>Dismiss</button>
                  {/if}
                  <button class="btn primary sm" onclick={() => accept(d)} disabled={busyKeys.has(d.key)}>
                    {#if busyKeys.has(d.key)}<Icon name="refresh" size={14} class="spin" />{:else}<Icon name="plus" size={14} />{/if}Add
                  </button>
                {/if}
              </div>
            </li>
          {/each}
        </ul>
      </section>
    {/each}
  {/if}
</div>

<style>
  .chk {
    gap: 0.35rem;
    cursor: pointer;
  }
  .grp {
    gap: 0.6rem;
  }
  .grp-h {
    display: flex;
    align-items: center;
    gap: 0.6rem;
  }
  .grp-h h2 {
    font-size: 1.05rem;
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    overflow: hidden;
  }
  li {
    display: flex;
    align-items: center;
    gap: 1rem;
    padding: 0.75rem 1rem;
    border-bottom: 1px solid var(--border);
  }
  li:last-child {
    border-bottom: 0;
  }
  li:hover {
    background: var(--surface-2);
  }
  li.dismissed {
    opacity: 0.55;
  }
  .main {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }
  .row0 {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    flex-wrap: wrap;
  }
  .nm {
    font-weight: 600;
  }
  .paths {
    display: flex;
    flex-direction: column;
    gap: 0.1rem;
    color: var(--text-faint);
    min-width: 0;
  }
  .acts {
    display: flex;
    gap: 0.4rem;
    flex: none;
  }
</style>
