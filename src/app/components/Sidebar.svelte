<script lang="ts">
  import { live } from "$lib/stores/live.svelte";
  import { gameHref, route } from "$lib/stores/router.svelte";
  import Icon, { type IconName } from "./Icon.svelte";

  const items: { id: string; label: string; icon: IconName; href: string }[] = [
    { id: "library", label: "Library", icon: "library", href: "#/library" },
    { id: "discover", label: "Discover", icon: "inbox", href: "#/discover" },
    { id: "add", label: "Add games", icon: "plus", href: "#/add" },
    { id: "activity", label: "Activity", icon: "activity", href: "#/activity" },
    { id: "friends", label: "Friends", icon: "users", href: "#/friends" },
    { id: "settings", label: "Settings", icon: "settings", href: "#/settings/general" },
  ];

  const current = $derived(route.parts[0] === "game" ? "library" : (route.parts[0] ?? "library"));

  function badge(id: string): number {
    if (id === "discover") return live.newDiscovered;
    if (id === "friends") return live.pendingFriends;
    return 0;
  }
</script>

<nav class="sidebar" aria-label="Main">
  <div class="brand">
    <div class="logo"><Icon name="trophy" size={18} /></div>
    <span class="name">Achievement Hunter</span>
  </div>
  <ul>
    {#each items as it (it.id)}
      {@const b = badge(it.id)}
      <li>
        <a href={it.href} class:active={current === it.id} aria-current={current === it.id ? "page" : undefined} title={it.label}>
          <Icon name={it.icon} />
          <span class="lbl">{it.label}</span>
          {#if b > 0}<span class="count-pill" aria-label="{b} new">{b}</span>{/if}
        </a>
      </li>
    {/each}
  </ul>
  <div class="spacer"></div>
  {#each live.nowPlaying as np (np.gameId + np.pid)}
    <a class="playing" href={gameHref(np.gameId)} title="Now playing: {np.gameName}">
      <span class="pulse"></span>
      <span class="txt">
        <span class="k">Now playing</span>
        <span class="g ellipsis">{np.gameName}</span>
      </span>
    </a>
  {/each}
</nav>

<style>
  .sidebar {
    width: var(--sidebar-w);
    flex: none;
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    padding: 0.9rem 0.6rem;
    background: var(--bg-elev);
    border-right: 1px solid var(--border);
    height: 100%;
    overflow-y: auto;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    padding: 0.2rem 0.5rem 1rem;
  }
  .logo {
    width: 32px;
    height: 32px;
    border-radius: 9px;
    display: grid;
    place-items: center;
    background: linear-gradient(135deg, var(--accent), color-mix(in srgb, var(--accent) 50%, #6a5cff));
    color: #fff;
    flex: none;
    box-shadow: 0 4px 14px color-mix(in srgb, var(--accent) 35%, transparent);
  }
  .name {
    font-weight: 750;
    font-size: 0.95rem;
    letter-spacing: -0.01em;
    line-height: 1.15;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  a {
    display: flex;
    align-items: center;
    gap: 0.7rem;
    padding: 0.55rem 0.7rem;
    border-radius: var(--r-sm);
    color: var(--text-dim);
    font-weight: 550;
    font-size: 0.9rem;
    text-decoration: none;
    transition: background 0.15s, color 0.15s;
    position: relative;
  }
  a:hover {
    background: var(--surface-2);
    color: var(--text);
    text-decoration: none;
  }
  a.active {
    background: var(--accent-soft);
    color: var(--text);
  }
  a.active::before {
    content: "";
    position: absolute;
    left: -0.6rem;
    top: 20%;
    bottom: 20%;
    width: 3px;
    border-radius: 0 3px 3px 0;
    background: var(--accent);
  }
  a.active :global(.icon) {
    color: var(--accent-strong);
  }
  .lbl {
    flex: 1;
  }
  .playing {
    background: color-mix(in srgb, var(--success) 10%, transparent);
    border: 1px solid color-mix(in srgb, var(--success) 30%, transparent);
    color: var(--text);
    margin-top: 0.3rem;
  }
  .pulse {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: var(--success);
    flex: none;
    animation: pulse 1.8s ease-out infinite;
  }
  @keyframes pulse {
    0% {
      box-shadow: 0 0 0 0 color-mix(in srgb, var(--success) 60%, transparent);
    }
    100% {
      box-shadow: 0 0 0 9px transparent;
    }
  }
  .txt {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .k {
    font-size: 0.68rem;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--success);
    font-weight: 700;
  }
  .g {
    font-size: 0.85rem;
  }

  @media (max-width: 900px) {
    .sidebar {
      width: 60px;
      padding: 0.9rem 0.4rem;
      align-items: center;
    }
    .name,
    .lbl,
    .txt {
      display: none;
    }
    .brand {
      padding: 0.2rem 0 1rem;
    }
    a {
      justify-content: center;
      padding: 0.6rem;
    }
    a.active::before {
      left: -0.4rem;
    }
    .count-pill {
      position: absolute;
      top: 1px;
      right: 1px;
      transform: scale(0.85);
    }
  }
</style>
