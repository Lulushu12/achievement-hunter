<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { api, events, on } from "$lib/api";
  import { errMsg, relTime, runnerLabel } from "$lib/format";
  import { settings } from "$lib/stores/settings.svelte";
  import type { DetectorStatus } from "$lib/types";
  import ErrorBox from "../../components/ErrorBox.svelte";
  import Icon from "../../components/Icon.svelte";
  import PathList from "../../components/PathList.svelte";
  import SettingRow from "../../components/SettingRow.svelte";
  import Toggle from "../../components/Toggle.svelte";

  const d = $derived(settings.value.detection);

  let status = $state<DetectorStatus[]>([]);
  let statusError = $state<string | null>(null);
  let statusLoaded = $state(false);
  let expanded = $state<Set<string>>(new Set());
  let unlisten: (() => void) | undefined;

  async function loadStatus() {
    try {
      status = await api.detectorStatus();
      statusError = null;
    } catch (e) {
      statusError = errMsg(e);
    }
    statusLoaded = true;
  }

  onMount(() => {
    loadStatus();
    on<DetectorStatus[] | DetectorStatus>(events.detectorStatus, (p) => {
      if (Array.isArray(p)) status = p;
      else if (p && typeof p === "object" && "kind" in p) {
        const i = status.findIndex((s) => s.kind === p.kind);
        if (i >= 0) status[i] = p;
        else status = [...status, p];
      } else loadStatus();
    })
      .then((u) => (unlisten = u))
      .catch(() => {});
  });
  onDestroy(() => unlisten?.());

  const KNOWN_RUNNERS = ["steam", "lutris", "heroic", "wine"];
  const runnerKeys = $derived([...new Set([...KNOWN_RUNNERS, ...Object.keys(d.runners)])]);
  const RUNNER_HINTS: Record<string, string> = {
    steam: "Steam libraries incl. Proton prefixes",
    lutris: "Lutris game database",
    heroic: "Heroic (Epic, GOG, Amazon)",
    wine: "Plain Wine prefixes (~/.wine and extra prefixes)",
  };

  function toggleExpand(kind: string) {
    const s = new Set(expanded);
    if (s.has(kind)) s.delete(kind);
    else s.add(kind);
    expanded = s;
  }

  const STATE_LABEL = { ok: "Running", idle: "Idle", error: "Error", disabled: "Disabled" } as const;
</script>

<section class="card">
  <div class="card-title">
    <Icon name="activity" size={16} />Live detector status
    <span class="spacer"></span>
    <a class="btn ghost sm" href="#/activity">Activity log</a>
    <button class="btn ghost icon sm" onclick={loadStatus} aria-label="Refresh status" title="Refresh"><Icon name="refresh" size={14} /></button>
  </div>
  <ErrorBox error={statusError} onretry={loadStatus} />
  {#if !statusLoaded}
    {#each Array(3) as _, i (i)}<div class="skeleton" style="height: 2.6rem; margin-bottom: 0.4rem"></div>{/each}
  {:else if status.length === 0}
    <p class="faint small">No detectors reported yet.</p>
  {:else}
    <ul class="status-list">
      {#each status as s (s.kind)}
        <li>
          <div class="st-row">
            <span class="dot {s.state}" title={STATE_LABEL[s.state] ?? s.state}></span>
            <div class="grow stack0">
              <span class="st-label">{s.label} <span class="faint tiny">· {STATE_LABEL[s.state] ?? s.state}</span></span>
              <span class="small muted detail">{s.detail}</span>
            </div>
            {#if s.lastEventAt}<span class="faint tiny">last event {relTime(s.lastEventAt)}</span>{/if}
            {#if s.watchedPaths.length}
              <button class="btn ghost sm" onclick={() => toggleExpand(s.kind)} aria-expanded={expanded.has(s.kind)}>
                {s.watchedPaths.length} path{s.watchedPaths.length === 1 ? "" : "s"}
                <Icon name="chevron-down" size={13} class={expanded.has(s.kind) ? "rot" : ""} />
              </button>
            {/if}
          </div>
          {#if expanded.has(s.kind)}
            <ul class="paths">
              {#each s.watchedPaths as p (p)}<li class="mono">{p}</li>{/each}
            </ul>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</section>

<section class="card">
  <div class="card-title">Detectors</div>
  <SettingRow label="Steam client cache" hint="Mirror unlocks from the Steam client's local stats — works for any game you own on Steam.">
    <Toggle bind:checked={d.steamClient} label="Steam client cache" />
  </SettingRow>
  <SettingRow label="Steam emulator files" hint="Watch achievement files written by Steam-API emulators (Goldberg, gbe_fork and similar) in all known prefixes.">
    <Toggle bind:checked={d.steamEmu} label="Steam emulator files" />
  </SettingRow>
  <SettingRow label="EA offline emulator records" hint="Watch the achievement records EA/Origin offline emulators write when a game grants an achievement (e.g. FIFA) in all known prefixes.">
    <Toggle bind:checked={d.eaEmu} label="EA offline emulator records" />
  </SettingRow>
  <SettingRow label="Xenia Canary (Xbox 360)" hint="Read achievement lists and unlocks from Xenia Canary profiles. Sign in to a profile in Xenia, or unlocks aren't saved.">
    <Toggle bind:checked={d.xenia} label="Xenia Canary (Xbox 360)" />
  </SettingRow>
  <SettingRow label="Detection rules" hint="Evaluate per-game rule files (save files, logs, registry…). Edit them on each game's page.">
    <Toggle bind:checked={d.rules} label="Detection rules" />
  </SettingRow>
  <SettingRow label="Watch running games" hint="Detect which game is running (by executable name) for playtime, “now playing” and rule triggers.">
    <Toggle bind:checked={d.processWatch} label="Watch running games" />
  </SettingRow>
  <SettingRow label="Process poll interval" hint="How often to check running processes.">
    <div class="row" style="gap: 0.4rem">
      <input class="input" type="number" min="1" max="120" bind:value={d.processPollSecs} aria-label="Process poll interval in seconds" disabled={!d.processWatch} />
      <span class="faint small">seconds</span>
    </div>
  </SettingRow>
  <SettingRow label="Rescan for new games" hint="How often to look for newly installed games. 0 disables periodic scans.">
    <div class="row" style="gap: 0.4rem">
      <input class="input" type="number" min="0" max="1440" bind:value={d.rescanMinutes} aria-label="Rescan interval in minutes" />
      <span class="faint small">minutes</span>
    </div>
  </SettingRow>
</section>

<section class="card">
  <div class="card-title">Runners to scan</div>
  {#each runnerKeys as r (r)}
    <SettingRow label={runnerLabel(r)} hint={RUNNER_HINTS[r]}>
      <Toggle
        checked={d.runners[r] ?? false}
        label="Scan {runnerLabel(r)}"
        onchange={(v) => (d.runners = { ...d.runners, [r]: v })}
      />
    </SettingRow>
  {/each}
</section>

<section class="card">
  <div class="card-title">Extra locations</div>
  <SettingRow label="Extra Wine prefixes" hint="Folders that contain a drive_c — scanned for games and emulator achievement files." stacked>
    <PathList bind:paths={d.extraPrefixes} label="prefix" emptyText="Only auto-detected prefixes are scanned." />
  </SettingRow>
  <SettingRow label="Extra emulator folders" hint="Folders that contain Steam-emulator achievement files (e.g. a custom GSE Saves location)." stacked>
    <PathList bind:paths={d.extraEmuDirs} label="emulator saves" emptyText="Only the default emulator locations are watched." />
  </SettingRow>
  <SettingRow label="Extra Steam library roots" hint="Additional Steam installs or library folders (e.g. on another drive, Flatpak Steam)." stacked>
    <PathList bind:paths={d.extraSteamRoots} label="steam" emptyText="Only auto-detected Steam roots are used." />
  </SettingRow>
</section>

<style>
  .status-list {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .status-list > li {
    border-bottom: 1px solid var(--border);
    padding: 0.55rem 0;
  }
  .status-list > li:last-child {
    border-bottom: 0;
  }
  .st-row {
    display: flex;
    align-items: center;
    gap: 0.75rem;
  }
  .stack0 {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .st-label {
    font-weight: 600;
    font-size: 0.9rem;
  }
  .detail {
    word-break: break-word;
  }
  .dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    flex: none;
    background: var(--text-faint);
  }
  .dot.ok {
    background: var(--success);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--success) 25%, transparent);
  }
  .dot.idle {
    background: var(--warn);
  }
  .dot.error {
    background: var(--danger);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--danger) 25%, transparent);
  }
  .paths {
    list-style: none;
    margin: 0.4rem 0 0 1.4rem;
    padding: 0.4rem 0.6rem;
    background: var(--bg-elev);
    border-radius: var(--r-sm);
    color: var(--text-dim);
    font-size: 0.78rem;
  }
  .paths li {
    padding: 0.1rem 0;
    word-break: break-all;
  }
  :global(.rot) {
    transform: rotate(180deg);
  }
</style>
