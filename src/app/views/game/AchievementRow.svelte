<script lang="ts">
  import { fmtDate, fmtDateTime, fmtPct, tierColor, tierFor, tierLabel, unlockSourceLabel } from "$lib/format";
  import { settings } from "$lib/stores/settings.svelte";
  import type { Achievement } from "$lib/types";
  import AchIcon from "../../components/AchIcon.svelte";
  import Avatar from "../../components/Avatar.svelte";
  import Icon from "../../components/Icon.svelte";

  let {
    a,
    secret,
    editMode,
    friends = [],
    ontoggle,
    onreveal,
    onedit,
    ondelete,
  }: {
    a: Achievement;
    secret: boolean;
    editMode: boolean;
    friends?: { name: string; at: string }[];
    ontoggle: () => void;
    onreveal: () => void;
    onedit: () => void;
    ondelete: () => void;
  } = $props();

  const ui = $derived(settings.value.ui);
  const theme = $derived(settings.value.notification);
  const locked = $derived(!a.unlockedAt);
  const tier = $derived(tierFor(a.rarityPct, theme));
</script>

<li class="ach" class:locked class:dim={locked && ui.lockedStyle === "dim"} class:unlocked={!locked}>
  <AchIcon icon={a.icon} iconLocked={a.iconLocked} {locked} secret={secret} size={52} />
  <div class="body">
    {#if secret}
      <button class="reveal" onclick={onreveal} title="Click to reveal">
        <span class="name">Secret achievement</span>
        <span class="desc">Hidden until unlocked — click to reveal</span>
      </button>
    {:else}
      <div class="name-row">
        <span class="name">{a.name}</span>
        {#if a.hidden}<span class="badge" title="Secret achievement"><Icon name="eye-off" size={11} />Secret</span>{/if}
        {#if a.custom}<span class="badge">Custom</span>{/if}
      </div>
      {#if a.description}<div class="desc">{a.description}</div>{/if}
    {/if}
    <div class="meta">
      {#if a.unlockedAt}
        <span class="when" title={fmtDateTime(a.unlockedAt)}><Icon name="check" size={12} />{fmtDate(a.unlockedAt)}</span>
        {#if a.unlockSource}<span class="badge src">{unlockSourceLabel(a.unlockSource)}</span>{/if}
      {/if}
      {#if friends.length}
        <span class="friends">
          {#each friends.slice(0, 5) as f (f.name)}
            <Avatar name={f.name} size={20} title="{f.name} — unlocked {fmtDate(f.at)}" />
          {/each}
          {#if friends.length > 5}<span class="faint tiny">+{friends.length - 5}</span>{/if}
        </span>
      {/if}
    </div>
  </div>
  <div class="right">
    {#if ui.showRarity && a.rarityPct != null}
      <span class="rarity" style:--t={tierColor(tier, theme)} title="{tierLabel(tier, theme)} — {a.rarityPct.toFixed(2)}% of players">
        <span class="gem"></span>{fmtPct(a.rarityPct)}
      </span>
    {/if}
    {#if ui.showPoints && a.points != null}
      <span class="points" title="Points">{a.points}<small>G</small></span>
    {/if}
    {#if editMode}
      <button class="btn ghost icon sm" onclick={onedit} aria-label="Edit {a.name}"><Icon name="edit" size={15} /></button>
      <button class="btn ghost icon sm del" onclick={ondelete} aria-label="Delete {a.name}"><Icon name="trash" size={15} /></button>
    {/if}
    <button
      class="toggle"
      class:on={!locked}
      onclick={ontoggle}
      aria-pressed={!locked}
      aria-label={locked ? `Mark ${secret ? "secret achievement" : a.name} as unlocked` : `Relock ${a.name}`}
      title={locked ? "Mark as unlocked" : "Unlocked — click to relock"}
    >
      <Icon name={locked ? "lock" : "check"} size={15} />
    </button>
  </div>
</li>

<style>
  .ach {
    display: flex;
    align-items: center;
    gap: 0.9rem;
    padding: var(--row-pad) 0.9rem;
    border-bottom: 1px solid var(--border);
    transition: background 0.15s, opacity 0.15s;
  }
  .ach:last-child {
    border-bottom: 0;
  }
  .ach:hover {
    background: var(--surface-2);
  }
  .dim {
    opacity: 0.6;
  }
  .dim:hover {
    opacity: 0.9;
  }
  .body {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
  }
  .name-row {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    flex-wrap: wrap;
  }
  .name {
    font-weight: 600;
    font-size: 0.95rem;
  }
  .unlocked .name {
    color: var(--text);
  }
  .desc {
    font-size: 0.86rem;
    color: var(--text-dim);
  }
  .reveal {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    border: 0;
    background: none;
    padding: 0;
    color: inherit;
    font: inherit;
    cursor: pointer;
    text-align: left;
  }
  .reveal .name {
    font-style: italic;
    color: var(--text-dim);
  }
  .reveal:hover .desc {
    color: var(--accent-strong);
  }
  .meta {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    flex-wrap: wrap;
    min-height: 0;
  }
  .meta:empty {
    display: none;
  }
  .when {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    font-size: 0.78rem;
    color: var(--success);
    font-weight: 550;
  }
  .src {
    font-size: 0.65rem;
  }
  .friends {
    display: inline-flex;
    align-items: center;
  }
  .friends :global(.av + .av) {
    margin-left: -6px;
  }
  .right {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    flex: none;
  }
  .rarity {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    font-size: 0.8rem;
    font-weight: 650;
    color: var(--t);
    font-variant-numeric: tabular-nums;
    min-width: 3.8rem;
    justify-content: flex-end;
  }
  .gem {
    width: 8px;
    height: 8px;
    transform: rotate(45deg);
    background: var(--t);
    border-radius: 1.5px;
    box-shadow: 0 0 6px var(--t);
  }
  .points {
    font-weight: 700;
    font-size: 0.9rem;
    min-width: 2.6rem;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .points small {
    font-size: 0.7rem;
    color: var(--text-faint);
    margin-left: 1px;
  }
  .del:hover {
    color: var(--danger);
  }
  .toggle {
    width: 2rem;
    height: 2rem;
    border-radius: 50%;
    border: 1.5px solid var(--border-strong);
    background: transparent;
    color: var(--text-faint);
    display: grid;
    place-items: center;
    cursor: pointer;
    transition: all 0.15s;
  }
  .toggle:hover {
    border-color: var(--accent);
    color: var(--accent-strong);
  }
  .toggle.on {
    background: var(--success);
    border-color: var(--success);
    color: #062a10;
  }
  .toggle.on:hover {
    background: color-mix(in srgb, var(--success) 70%, var(--danger));
  }
</style>
