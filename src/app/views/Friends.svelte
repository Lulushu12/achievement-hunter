<script lang="ts">
  import { untrack } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api } from "$lib/api";
  import { attempt } from "$lib/gameActions";
  import { copyText, errMsg, relTime } from "$lib/format";
  import { live } from "$lib/stores/live.svelte";
  import { settings } from "$lib/stores/settings.svelte";
  import { confirmDialog, notify } from "$lib/stores/ui.svelte";
  import type { Friend, MyProfile } from "$lib/types";
  import Avatar from "../components/Avatar.svelte";
  import EmptyState from "../components/EmptyState.svelte";
  import ErrorBox from "../components/ErrorBox.svelte";
  import Icon from "../components/Icon.svelte";
  import PathInput from "../components/PathInput.svelte";
  import Toggle from "../components/Toggle.svelte";

  let profile = $state<MyProfile | null>(null);
  let profileError = $state<string | null>(null);
  let exporting = $state(false);
  let lastExport = $state<string | null>(null);

  const sharing = $derived(settings.value.sharing);

  async function loadProfile() {
    try {
      profile = await api.myProfile();
      profileError = null;
    } catch (e) {
      profileError = errMsg(e);
    }
  }

  $effect(() => {
    void live.friendsVersion;
    untrack(() => {
      loadProfile();
      live.refreshFriends();
    });
  });

  const pending = $derived(live.friends.filter((f) => !f.approved));
  const approved = $derived(live.friends.filter((f) => f.approved));

  async function copy(text: string, what: string) {
    if (await copyText(text)) notify.ok(`${what} copied`);
    else notify.error("Couldn't copy to clipboard");
  }

  async function exportNow() {
    exporting = true;
    try {
      lastExport = await api.exportProfile(null);
      notify.ok("Profile exported", lastExport);
    } catch (e) {
      notify.error("Export failed", errMsg(e));
    }
    exporting = false;
  }

  async function importProfile() {
    try {
      const path = await open({ multiple: false, directory: false });
      if (typeof path !== "string") return;
      const r = await api.importFile(path);
      live.refreshFriends();
      notify.ok("Imported", r.friend ? `${r.friend.name} — approve below after verifying.` : r.messages.join("\n"));
    } catch (e) {
      notify.error("Import failed", errMsg(e));
    }
  }

  async function approve(f: Friend) {
    if (await attempt("Couldn't approve", api.approveFriend(f.publicKey, true))) {
      notify.ok(`${f.name} approved`);
      live.refreshFriends();
    }
  }

  async function deny(f: Friend) {
    const ok = await confirmDialog({
      title: `Deny ${f.name}?`,
      message: "The request is removed. If their profile file is still in the shared folder, it may show up again on the next sync.",
      confirmLabel: "Deny",
      danger: true,
    });
    if (ok && (await attempt("Couldn't deny", api.removeFriend(f.publicKey)))) live.refreshFriends();
  }

  async function remove(f: Friend) {
    const ok = await confirmDialog({
      title: `Remove ${f.name}?`,
      message: "Their progress will no longer be shown on your game pages.",
      confirmLabel: "Remove friend",
      danger: true,
    });
    if (ok && (await attempt("Couldn't remove", api.removeFriend(f.publicKey)))) live.refreshFriends();
  }
</script>

<div class="page">
  <div class="page-header">
    <div class="grow">
      <h1>Friends</h1>
      <div class="sub">Compare progress through a shared folder (Syncthing, Nextcloud, a USB stick…) — no accounts, no servers.</div>
    </div>
    <button class="btn" onclick={importProfile}><Icon name="download" size={15} />Import profile file…</button>
  </div>

  <div class="top">
    <section class="card me">
      <div class="card-title"><Icon name="user" size={16} />My profile</div>
      <ErrorBox error={profileError} onretry={loadProfile} />
      <div class="me-row">
        <Avatar name={sharing.profileName || profile?.name || "Me"} size={56} />
        <div class="stack grow">
          <label class="field">
            <span>Display name</span>
            <input class="input" bind:value={sharing.profileName} placeholder="How friends will see you" />
          </label>
        </div>
      </div>
      <div class="field">
        <span class="label">Fingerprint</span>
        <div class="fp">
          <Icon name="fingerprint" size={18} />
          <span class="mono fp-v">{profile?.fingerprint ?? "—"}</span>
          <button class="btn ghost sm" onclick={() => profile && copy(profile.fingerprint, "Fingerprint")} disabled={!profile}>
            <Icon name="copy" size={14} />Copy
          </button>
        </div>
        <span class="hint">Read this to your friends so they can verify your profile is really yours.</span>
      </div>
      <div class="row wrap">
        <button class="btn primary" onclick={exportNow} disabled={exporting}>
          <Icon name="upload" size={15} />{exporting ? "Exporting…" : "Export profile now"}
        </button>
        {#if profile}
          <button class="btn ghost sm" onclick={() => profile && copy(profile.publicKey, "Public key")}>Copy public key</button>
        {/if}
      </div>
      {#if lastExport}<span class="mono faint tiny ellipsis" title={lastExport}>Last export: {lastExport}</span>{/if}
    </section>

    <section class="card stack">
      <div class="card-title"><Icon name="share" size={16} />Shared folder</div>
      <p class="muted small">
        Your signed profile is written here, and your friends' profiles are read from here. Sync this folder with them
        using any file-sync tool.
      </p>
      <PathInput bind:value={sharing.sharedFolder} label="Shared folder" placeholder="Choose a synced folder…" />
      <div class="row">
        <Toggle bind:checked={sharing.autoExport} label="Auto export" />
        <span class="small">Re-export my profile after every unlock</span>
      </div>
      <div class="row">
        <Toggle bind:checked={sharing.showFriends} label="Show friends" />
        <span class="small">Show friends' progress on game pages</span>
      </div>
    </section>
  </div>

  {#if pending.length}
    <section class="stack">
      <h2 class="sec-h">Friend requests <span class="count-pill">{pending.length}</span></h2>
      <div class="info-box">
        <Icon name="shield" size={16} />
        <span>
          Before approving, <b>verify the fingerprint with your friend out-of-band</b> (voice, chat, in person). Anyone
          with access to the shared folder could drop a profile file there — the fingerprint is how you know it's really them.
        </span>
      </div>
      <ul class="card list">
        {#each pending as f (f.publicKey)}
          <li>
            <Avatar name={f.name} size={40} />
            <div class="grow stack0">
              <span class="nm">{f.name}</span>
              <span class="mono fp-sm"><Icon name="fingerprint" size={13} /> {f.fingerprint}</span>
              <span class="faint tiny">{f.games} games · {f.unlocked} unlocks{#if f.lastSeen} · seen {relTime(f.lastSeen)}{/if}</span>
            </div>
            <button class="btn ghost" onclick={() => deny(f)}>Deny</button>
            <button class="btn primary" onclick={() => approve(f)}><Icon name="user-check" size={15} />Approve</button>
          </li>
        {/each}
      </ul>
    </section>
  {/if}

  <section class="stack">
    <h2 class="sec-h">Friends <span class="faint">{approved.length}</span></h2>
    {#if approved.length === 0}
      <EmptyState
        compact
        icon="users"
        title="No friends yet"
        text="Pick a shared folder above and ask a friend to do the same with a synced copy. Their profile appears here as a request once it syncs — or import their profile file directly."
      />
    {:else}
      <div class="fgrid">
        {#each approved as f (f.publicKey)}
          <div class="card friend">
            <div class="row">
              <Avatar name={f.name} size={44} />
              <div class="grow stack0">
                <span class="nm ellipsis">{f.name}</span>
                <span class="mono faint tiny ellipsis">{f.fingerprint}</span>
              </div>
              <button class="btn ghost icon sm" onclick={() => remove(f)} aria-label="Remove {f.name}" title="Remove">
                <Icon name="trash" size={14} />
              </button>
            </div>
            <div class="fstats">
              <div><b>{f.games}</b><span>games</span></div>
              <div><b>{f.unlocked.toLocaleString()}</b><span>unlocks</span></div>
              <div><b class="sm">{f.lastSeen ? relTime(f.lastSeen) : "—"}</b><span>last sync</span></div>
            </div>
          </div>
        {/each}
      </div>
    {/if}
  </section>
</div>

<style>
  .top {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: calc(var(--gap) * 1.4);
    align-items: start;
  }
  @media (max-width: 950px) {
    .top {
      grid-template-columns: 1fr;
    }
  }
  .me {
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
  }
  .me .card-title {
    margin-bottom: 0;
  }
  .me-row {
    display: flex;
    gap: 0.9rem;
    align-items: flex-end;
  }
  .fp {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    padding: 0.5rem 0.4rem 0.5rem 0.7rem;
    background: var(--bg-elev);
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    color: var(--accent-strong);
  }
  .fp-v {
    flex: 1;
    font-size: 1rem;
    letter-spacing: 0.08em;
    color: var(--text);
    font-weight: 600;
  }
  .sec-h {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    font-size: 1.05rem;
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .list li {
    display: flex;
    align-items: center;
    gap: 0.8rem;
    padding: 0.8rem 1rem;
    border-bottom: 1px solid var(--border);
  }
  .list li:last-child {
    border-bottom: 0;
  }
  .stack0 {
    display: flex;
    flex-direction: column;
    min-width: 0;
    gap: 0.1rem;
  }
  .nm {
    font-weight: 650;
  }
  .fp-sm {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    font-size: 0.85rem;
    letter-spacing: 0.06em;
  }
  .fgrid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    gap: var(--gap);
  }
  .friend {
    display: flex;
    flex-direction: column;
    gap: 0.8rem;
  }
  .fstats {
    display: flex;
    justify-content: space-between;
  }
  .fstats div {
    display: flex;
    flex-direction: column;
  }
  .fstats b {
    font-size: 1.15rem;
  }
  .fstats b.sm {
    font-size: 0.9rem;
    padding-top: 0.2rem;
  }
  .fstats span {
    font-size: 0.72rem;
    color: var(--text-faint);
  }
</style>
