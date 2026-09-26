<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { api } from "$lib/api";
  import { attempt } from "$lib/gameActions";
  import { errMsg, fmtDateTime } from "$lib/format";
  import { live } from "$lib/stores/live.svelte";
  import { go } from "$lib/stores/router.svelte";
  import { confirmDialog, notify } from "$lib/stores/ui.svelte";
  import type { Game, GameDetail, GamePatch } from "$lib/types";
  import ChipsInput from "../../components/ChipsInput.svelte";
  import Cover from "../../components/Cover.svelte";
  import Icon from "../../components/Icon.svelte";
  import PathInput from "../../components/PathInput.svelte";

  let { detail }: { detail: GameDetail } = $props();

  interface Draft {
    name: string;
    sortName: string;
    steamAppid: string;
    exeNames: string[];
    runner: string;
    installPath: string | null;
    prefixPath: string | null;
    notes: string;
  }

  function toDraft(g: Game): Draft {
    return {
      name: g.name,
      sortName: g.sortName ?? "",
      steamAppid: g.steamAppid != null ? String(g.steamAppid) : "",
      exeNames: [...g.exeNames],
      runner: g.runner ?? "",
      installPath: g.installPath,
      prefixPath: g.prefixPath,
      notes: g.notes,
    };
  }

  // svelte-ignore state_referenced_locally
  let base = $state(toDraft(detail.game));
  // svelte-ignore state_referenced_locally
  let draft = $state(toDraft(detail.game));
  let saving = $state(false);
  let coverUrl = $state("");
  let coverBusy = $state(false);

  const dirty = $derived(JSON.stringify(draft) !== JSON.stringify(base));

  // Pick up backend changes (e.g. discovery filled a path) unless the user is mid-edit.
  $effect(() => {
    const fresh = toDraft(detail.game);
    if (JSON.stringify(fresh) === JSON.stringify($state.snapshot(base))) return;
    const wasDirty = JSON.stringify($state.snapshot(draft)) !== JSON.stringify($state.snapshot(base));
    base = fresh;
    if (!wasDirty) draft = structuredClone(fresh);
  });

  const appidValid = $derived(draft.steamAppid.trim() === "" || /^\d+$/.test(draft.steamAppid.trim()));

  async function saveGame() {
    if (!draft.name.trim() || !appidValid) return;
    const patch: GamePatch = {};
    if (draft.name.trim() !== base.name) patch.name = draft.name.trim();
    if (draft.sortName.trim() !== base.sortName) patch.sortName = draft.sortName.trim();
    if (draft.steamAppid.trim() !== base.steamAppid)
      patch.steamAppid = draft.steamAppid.trim() ? Number(draft.steamAppid.trim()) : null;
    if (JSON.stringify(draft.exeNames) !== JSON.stringify(base.exeNames)) patch.exeNames = [...draft.exeNames];
    if (draft.runner.trim() !== base.runner) patch.runner = draft.runner.trim() || null;
    if (draft.installPath !== base.installPath) patch.installPath = draft.installPath;
    if (draft.prefixPath !== base.prefixPath) patch.prefixPath = draft.prefixPath;
    if (draft.notes !== base.notes) patch.notes = draft.notes;
    saving = true;
    if (await attempt("Couldn't save game", api.updateGame(detail.game.id, patch))) {
      base = structuredClone($state.snapshot(draft));
      notify.ok("Game saved");
    }
    saving = false;
  }

  async function setCover(ref: string) {
    coverBusy = true;
    if (await attempt("Couldn't set cover", api.setGameCover(detail.game.id, ref))) {
      coverUrl = "";
      notify.ok("Cover updated");
    }
    coverBusy = false;
  }

  async function pickCover() {
    try {
      const r = await open({
        multiple: false,
        directory: false,
        filters: [{ name: "Images", extensions: ["png", "jpg", "jpeg", "webp", "gif", "bmp"] }],
      });
      if (typeof r === "string") await setCover(r);
    } catch (e) {
      notify.error("Couldn't open the file picker", errMsg(e));
    }
  }

  async function deleteGame() {
    const ok = await confirmDialog({
      title: `Delete ${detail.game.name}?`,
      message:
        "The game, all its achievement lists, unlock history, playtime and notes will be permanently removed from your library. Files on disk are not touched.",
      confirmLabel: "Delete game",
      danger: true,
    });
    if (ok && (await attempt("Couldn't delete game", api.deleteGame(detail.game.id)))) {
      notify.ok("Game deleted", detail.game.name);
      go("/library");
    }
  }

  const RUNNERS = ["steam", "lutris", "heroic", "wine", "native"];
</script>

<div class="grid">
  <form
    class="card stack"
    onsubmit={(e) => {
      e.preventDefault();
      saveGame();
    }}
  >
    <div class="card-title"><Icon name="gamepad" size={16} />Game details</div>
    <div class="two">
      <label class="field">
        <span>Name</span>
        <input class="input" bind:value={draft.name} required />
      </label>
      <label class="field">
        <span>Sort name</span>
        <input class="input" bind:value={draft.sortName} placeholder="e.g. Witcher 3" />
        <span class="hint">Used when sorting by name (leave empty to use the name).</span>
      </label>
    </div>
    <div class="two">
      <label class="field">
        <span>Steam appid</span>
        <input class="input" inputmode="numeric" bind:value={draft.steamAppid} placeholder="e.g. 292030" aria-invalid={!appidValid} />
        {#if !appidValid}<span class="hint err">Digits only.</span>{:else}<span class="hint">Links Steam cache &amp; emulator unlocks to this game.</span>{/if}
      </label>
      <label class="field">
        <span>Runner</span>
        <input class="input" list="runner-list" bind:value={draft.runner} placeholder="steam, lutris, heroic, wine…" />
        <datalist id="runner-list">{#each RUNNERS as r (r)}<option value={r}></option>{/each}</datalist>
      </label>
    </div>
    <div class="field">
      <span>Executable names</span>
      <ChipsInput bind:values={draft.exeNames} placeholder="GRID.exe — press Enter to add" label="Executable names" />
      <span class="hint">Used to detect the game running (case-insensitive). Needed for playtime, “now playing” and rule triggers.</span>
    </div>
    <div class="field">
      <span>Install folder</span>
      <PathInput bind:value={draft.installPath} label="Install folder" />
    </div>
    <div class="field">
      <span>Wine prefix</span>
      <PathInput bind:value={draft.prefixPath} label="Wine prefix" placeholder="Folder that contains drive_c" />
    </div>
    <label class="field">
      <span>Notes</span>
      <textarea class="textarea" rows="4" bind:value={draft.notes} placeholder="Tips, missables, save file locations…"></textarea>
    </label>
    <div class="row save-row">
      <span class="faint small grow">Added {fmtDateTime(detail.game.addedAt)}</span>
      {#if dirty}
        <button type="button" class="btn ghost" onclick={() => (draft = structuredClone($state.snapshot(base)))}>Discard</button>
      {/if}
      <button type="submit" class="btn primary" disabled={!dirty || saving || !draft.name.trim() || !appidValid}>
        <Icon name="check" size={15} />Save changes
      </button>
    </div>
  </form>

  <div class="stack side">
    <div class="card stack">
      <div class="card-title"><Icon name="image" size={16} />Cover art</div>
      <div class="row" style="align-items: flex-start">
        <Cover src={detail.game.cover} name={detail.game.name} class="cover-prev" />
        <div class="stack grow">
          <button class="btn" onclick={pickCover} disabled={coverBusy}><Icon name="folder" size={15} />Choose image…</button>
          <form
            class="row"
            style="gap: 0.35rem"
            onsubmit={(e) => {
              e.preventDefault();
              if (coverUrl.trim()) setCover(coverUrl.trim());
            }}
          >
            <input class="input grow" placeholder="https://… image URL" aria-label="Cover image URL" bind:value={coverUrl} />
            <button class="btn" type="submit" disabled={!coverUrl.trim() || coverBusy}>Use</button>
          </form>
          <span class="hint faint tiny">Portrait art (600×900) looks best. Images are cached locally.</span>
        </div>
      </div>
    </div>

    <div class="card stack">
      <div class="card-title"><Icon name="tag" size={16} />Collections</div>
      {#if live.collections.length === 0}
        <span class="faint small">No collections yet — create one from the library.</span>
      {:else}
        <div class="stack cols">
          {#each live.collections as c (c.id)}
            {@const member = detail.collections.includes(c.id)}
            <label class="row small col">
              <input
                type="checkbox"
                checked={member}
                onchange={() => attempt("Couldn't update collection", api.setGameCollection(detail.game.id, c.id, !member))}
              />
              <span class="cdot" style:background={c.color}></span>{c.name}
            </label>
          {/each}
        </div>
      {/if}
    </div>

    <div class="card stack">
      <div class="card-title"><Icon name="eye-off" size={16} />Visibility</div>
      <label class="row small">
        <input
          type="checkbox"
          checked={detail.game.hidden}
          onchange={() => attempt("Couldn't update game", api.updateGame(detail.game.id, { hidden: !detail.game.hidden }))}
        />
        Hide from the library (still tracked)
      </label>
    </div>

    <div class="card stack danger-zone">
      <div class="card-title"><Icon name="alert" size={16} />Danger zone</div>
      <p class="small muted">Removes the game and its unlock history from Achievement Hunter.</p>
      <button class="btn danger" onclick={deleteGame}><Icon name="trash" size={15} />Delete game</button>
    </div>
  </div>
</div>

<style>
  .grid {
    display: grid;
    grid-template-columns: minmax(0, 1.7fr) minmax(260px, 1fr);
    gap: calc(var(--gap) * 1.4);
    align-items: start;
  }
  @media (max-width: 1000px) {
    .grid {
      grid-template-columns: 1fr;
    }
  }
  .two {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--gap);
  }
  .err {
    color: var(--danger);
  }
  .save-row {
    border-top: 1px solid var(--border);
    padding-top: 0.8rem;
    gap: 0.5rem;
  }
  .side :global(.cover-prev) {
    width: 84px;
    aspect-ratio: 2 / 3;
    border-radius: var(--r-sm);
    flex: none;
  }
  .cols {
    gap: 0.35rem;
  }
  .col {
    gap: 0.5rem;
    cursor: pointer;
  }
  .cdot {
    width: 9px;
    height: 9px;
    border-radius: 50%;
  }
  .danger-zone {
    border-color: color-mix(in srgb, var(--danger) 30%, var(--border));
  }
  .danger-zone .card-title {
    color: var(--danger);
    margin-bottom: 0;
  }
  .danger-zone .btn {
    align-self: flex-start;
  }
  .card-title {
    margin-bottom: 0.2rem;
  }
</style>
