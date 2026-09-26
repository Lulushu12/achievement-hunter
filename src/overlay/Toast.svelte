<script module lang="ts">
  let scopeCounter = 0;
</script>

<script lang="ts">
  // Renders ONE toast exactly as the overlay shows it. Also used as the live preview in the
  // settings page, so it lays out as a normal block of (width*scale × height*scale) and never
  // positions itself; placement belongs to the overlay page.
  //
  // Styling hooks for theme.customCss (always scoped to this toast):
  //   .toast[data-preset][data-tier][data-kind], .toast-icon, .title, .name, .description,
  //   .meta, .game, .points, .rarity, .progress, .progress-bar, .progress-fill, .tier
  import type { NotificationTheme, OverlayInfo, UnlockEvent } from "$lib/types";
  import { buildModel, renderTemplate, TROPHY_COLORS } from "./model";
  import { scopeCss } from "./scopeCss";

  let {
    event,
    info,
    theme,
    animate = true,
    completion,
    leaving = false,
  }: {
    event?: UnlockEvent;
    info?: OverlayInfo;
    theme: NotificationTheme;
    animate?: boolean;
    /** Overlay-only: false = render an isCompletion event as its unlock toast; true/undefined = completion toast. */
    completion?: boolean;
    /** Overlay-only: play the exit animation. */
    leaving?: boolean;
  } = $props();

  const scope = `ah${++scopeCounter}`;
  let host: HTMLDivElement | undefined = $state();

  const m = $derived(buildModel(theme, event, info, completion));
  const PRESETS = ["xbox360", "steam", "ps3", "ps5", "minimal", "retro", "custom"];
  const preset = $derived(
    theme.preset === "custom" && !theme.customTemplate?.trim()
      ? "minimal"
      : PRESETS.includes(theme.preset) ? theme.preset : "xbox360",
  );
  const W = $derived(Math.max(1, theme.width || 420));
  const H = $derived(Math.max(1, theme.height || 96));
  const S = $derived(Number.isFinite(theme.scale) && theme.scale > 0.05 ? theme.scale : 1);
  const radius = $derived(Math.min(Math.max(0, theme.borderRadius ?? 0), H / 2));
  const opacity = $derived(Math.min(1, Math.max(0, Number.isFinite(theme.opacity) ? theme.opacity : 1)));
  const defaultFont = $derived(!theme.fontFamily || theme.fontFamily.trim() === "system-ui, sans-serif");
  const font = $derived(
    preset === "retro" && defaultFont
      ? `ui-monospace, "DejaVu Sans Mono", "Liberation Mono", monospace`
      : theme.fontFamily || "system-ui, sans-serif",
  );
  const fromTop = $derived((theme.position || "").startsWith("top"));
  const anim = $derived(animate ? theme.animation || "slide" : "none");
  const enterClass = $derived(
    anim === "none" ? "" : anim === "slide" ? (fromTop ? "in-down" : "in-up") : `in-${anim}`,
  );
  const exitClass = $derived(
    anim === "none" ? "" : anim === "slide" ? (fromTop ? "out-up" : "out-down") : `out-${anim}`,
  );

  const heading = $derived.by(() => {
    if (m.kind === "info") return m.name;
    const c = m.kind === "completion";
    const rareWord = m.tier === "rare" || m.tier === "ultra_rare" ? `${m.tierLabel} achievement` : "Achievement";
    switch (preset) {
      case "steam": return c ? "Game Completed!" : "Achievement Unlocked!";
      case "ps3": return c ? "You have earned a platinum trophy." : "You have earned a trophy.";
      case "ps5": return c ? "Platinum trophy earned" : "Trophy earned";
      case "retro": return c ? "GAME COMPLETE!" : m.tier === "ultra_rare" ? "LEGENDARY UNLOCK!" : "ACHIEVEMENT UNLOCKED!";
      default: return c ? "Game completed" : `${rareWord} unlocked`;
    }
  });
  const main = $derived(m.kind === "info" ? m.description : m.name);
  const sub = $derived(m.kind === "info" || !theme.showDescription ? "" : m.description);
  const showPts = $derived(theme.showPoints && m.points != null && m.kind === "unlock");
  const meta = $derived.by(() => {
    const out: { cls: string; text: string }[] = [];
    if (m.kind === "info") return out;
    if (theme.showGameName && m.game && m.kind !== "completion") out.push({ cls: "game", text: m.game });
    if (showPts && preset !== "xbox360" && preset !== "retro") out.push({ cls: "points", text: `${m.points} pts` });
    if (theme.showRarity && m.rarityText) out.push({ cls: "rarity", text: `${m.rarityText} of players` });
    if (theme.showProgress && m.progressText && preset !== "ps5") out.push({ cls: "progress", text: m.progressText });
    return out;
  });
  const iconSrc = $derived(theme.showIcon ? m.icon : undefined);
  const trophyColor = $derived(TROPHY_COLORS[m.trophy]);
  const bg = $derived(`color-mix(in srgb, ${theme.background || "#1e1e1e"} ${Math.round(opacity * 100)}%, transparent)`);
  const custom = $derived(
    preset === "custom" && theme.customTemplate ? renderTemplate(theme.customTemplate, m) : "",
  );
  const scopedCss = $derived(scopeCss(theme.customCss || "", `[data-ah-scope="${scope}"]`));

  // textContent (never innerHTML) so CSS text cannot break out of the style element.
  $effect(() => {
    if (!host || !scopedCss) return;
    const el = document.createElement("style");
    el.textContent = scopedCss;
    host.appendChild(el);
    return () => el.remove();
  });

  let failedIcon = $state<string | undefined>();
  const icon = $derived(iconSrc && iconSrc !== failedIcon ? iconSrc : undefined);
</script>

{#snippet trophy()}
  <svg class="glyph" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
    <path d="M7 3h10v6a5 5 0 0 1-10 0z" />
    <path d="M7 5H4.5v2a3 3 0 0 0 3 3M17 5h2.5v2a3 3 0 0 1-3 3" fill="none" stroke="currentColor" stroke-width="1.6" />
    <rect x="11" y="13" width="2" height="4" />
    <rect x="7.5" y="17" width="9" height="3" rx="1" />
  </svg>
{/snippet}

{#snippet infoGlyph()}
  <svg class="glyph" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
    <circle cx="12" cy="12" r="9.5" fill="none" stroke="currentColor" stroke-width="2" />
    <rect x="11" y="10" width="2" height="7" rx="1" />
    <circle cx="12" cy="7" r="1.3" />
  </svg>
{/snippet}

{#snippet glyph()}
  {#if m.kind === "info"}{@render infoGlyph()}{:else}{@render trophy()}{/if}
{/snippet}

{#snippet iconOr()}
  {#if icon}
    <img src={icon} alt="" draggable="false" onerror={() => (failedIcon = icon)} />
  {:else}
    {@render glyph()}
  {/if}
{/snippet}

{#snippet metaLine()}
  {#if meta.length}
    <div class="meta">
      {#each meta as item, i (item.cls)}{#if i > 0}<span class="sep">·</span>{/if}<span class={item.cls}>{item.text}</span>{/each}
    </div>
  {/if}
{/snippet}

<div
  class="ah-toast-host"
  class:animate
  class:glow={m.glow && preset !== "retro"}
  class:ultra={m.tier === "ultra_rare" || m.tier === "completion"}
  data-ah-scope={scope}
  data-preset={preset}
  bind:this={host}
  style:width="{W * S}px"
  style:height="{H * S}px"
  style:--hr="{preset === "retro" ? 0 : radius * S}px"
  style:--tier={m.tierAccent}
>
  <div class="ah-anim {leaving ? exitClass : enterClass}">
    <div
      class="toast preset-{preset}"
      class:animate
      class:glow={m.glow}
      class:special={m.special}
      class:ultra={m.tier === "ultra_rare" || m.tier === "completion"}
      data-preset={preset}
      data-tier={m.tier}
      data-kind={m.kind}
      style:width="{W}px"
      style:height="{H}px"
      style:transform={S === 1 ? undefined : `scale(${S})`}
      style:--w="{W}px"
      style:--h="{H}px"
      style:--r="{radius}px"
      style:--bg={bg}
      style:--bg-solid={theme.background || "#1e1e1e"}
      style:--fg={theme.textColor || "#ffffff"}
      style:--accent={m.accent}
      style:--tier={m.tierAccent}
      style:--trophy={trophyColor}
      style:--font={font}
      style:--progress="{m.progressPct}%"
    >
      {#if preset === "custom"}
        <div class="custom-body">{@html custom}</div>
      {:else if preset === "xbox360"}
        <div class="toast-icon badge">{@render iconOr()}</div>
        <div class="text">
          <div class="title">{heading}</div>
          <div class="name">
            {#if showPts}<span class="points">{m.points}G</span><span class="dash">{" – "}</span>{/if}{main}
          </div>
          {#if sub}<div class="description">{sub}</div>{/if}
          {@render metaLine()}
        </div>
      {:else if preset === "steam"}
        <div class="toast-icon">{@render iconOr()}</div>
        <div class="text">
          <div class="title">{heading}</div>
          <div class="name">{main}</div>
          {#if sub}<div class="description">{sub}</div>{/if}
          {@render metaLine()}
        </div>
      {:else if preset === "ps3"}
        <div class="toast-icon">
          {#if icon}{@render iconOr()}{:else}<span class="trophy-big">{@render glyph()}</span>{/if}
        </div>
        <div class="text">
          <div class="title">{heading}</div>
          <div class="name">
            {#if m.kind !== "info"}<span class="trophy-small">{@render trophy()}</span>{/if}<span>{main}</span>
          </div>
          {#if sub}<div class="description">{sub}</div>{/if}
          {@render metaLine()}
        </div>
      {:else if preset === "ps5"}
        <div class="toast-icon">{@render iconOr()}</div>
        <div class="text">
          <div class="title">
            {#if m.kind !== "info"}<span class="trophy-small">{@render trophy()}</span><span class="tier">{m.tierLabel}</span><span class="sep">·</span>{/if}<span>{heading}</span>
          </div>
          <div class="name">{main}</div>
          {#if sub}<div class="description">{sub}</div>{/if}
          {@render metaLine()}
          {#if theme.showProgress && m.total > 0}
            <div class="progress-row">
              <div class="progress-bar"><div class="progress-fill"></div></div>
              <span class="progress">{Math.round(m.progressPct)}%</span>
            </div>
          {/if}
        </div>
      {:else if preset === "retro"}
        <div class="toast-icon">{@render iconOr()}</div>
        <div class="text">
          <div class="title">{heading}</div>
          <div class="name">{main}</div>
          {#if sub}<div class="description">{sub}</div>{/if}
          {@render metaLine()}
        </div>
        {#if showPts}<div class="points">+{m.points}</div>{/if}
      {:else}
        <div class="toast-icon">{@render iconOr()}</div>
        <div class="text">
          <div class="name">{main}</div>
          <div class="title">{m.kind === "info" ? heading : `${heading}${theme.showGameName && m.game && m.kind === "unlock" ? ` · ${m.game}` : ""}`}</div>
          {#if sub}<div class="description">{sub}</div>{/if}
          {@render metaLine()}
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  /* On a transparent WebKitGTK surface, pixels a moving element leaves behind are not
     cleared (they ghost until the element is removed). So all motion is clipped to the
     host box, which the finished toast covers exactly and whose removal repaints it, and
     everything drawn outside it (glow, drop shadow) is static on the host. */
  .ah-toast-host {
    position: relative;
    display: block;
    flex: none;
    overflow: hidden;
    border-radius: var(--hr);
  }
  .ah-toast-host.glow {
    box-shadow:
      0 0 0 1.5px var(--tier),
      0 0 14px 2px color-mix(in srgb, var(--tier) 65%, transparent);
  }
  .ah-toast-host.glow.ultra {
    box-shadow:
      0 0 0 2px var(--tier),
      0 0 20px 5px color-mix(in srgb, var(--tier) 75%, transparent);
  }
  .ah-toast-host.glow.animate { animation: glow-in 500ms ease-out 450ms both; }
  @keyframes glow-in { from { box-shadow: 0 0 0 0 transparent, 0 0 0 0 transparent; } }
  .ah-toast-host[data-preset="ps5"]:not(.glow) { box-shadow: 0 4px 14px rgba(0, 0, 0, 0.35); }
  .ah-anim {
    position: relative;
    top: 0;
    width: 100%;
    height: 100%;
  }

  /* ---------------------------------------------------------------- enter / exit */
  .in-up { animation: in-up 520ms cubic-bezier(0.2, 0.9, 0.3, 1.1) both; }
  .in-down { animation: in-down 520ms cubic-bezier(0.2, 0.9, 0.3, 1.1) both; }
  .in-fade { animation: in-fade 400ms ease-out both; }
  .in-pop { animation: in-pop 420ms cubic-bezier(0.2, 0.9, 0.3, 1) both; }
  .out-down { animation: out-down 380ms ease-in both; }
  .out-up { animation: out-up 380ms ease-in both; }
  .out-fade { animation: out-fade 380ms ease-in both; }
  .out-pop { animation: out-pop 320ms ease-in both; }

  @keyframes in-up { from { top: calc(100% + 40px); opacity: 0; } to { top: 0; opacity: 1; } }
  @keyframes in-down { from { top: calc(-100% - 40px); opacity: 0; } to { top: 0; opacity: 1; } }
  @keyframes in-fade { from { opacity: 0; } to { opacity: 1; } }
  @keyframes in-pop { from { transform: scale(0.6); opacity: 0; } to { transform: none; opacity: 1; } }
  @keyframes out-down { from { top: 0; opacity: 1; } to { top: calc(100% + 40px); opacity: 0; } }
  @keyframes out-up { from { top: 0; opacity: 1; } to { top: calc(-100% - 40px); opacity: 0; } }
  @keyframes out-fade { from { opacity: 1; } to { opacity: 0; } }
  @keyframes out-pop { from { transform: none; opacity: 1; } to { transform: scale(1.06); opacity: 0; } }

  /* ---------------------------------------------------------------- shared */
  .toast {
    position: relative;
    box-sizing: border-box;
    transform-origin: 0 0;
    display: flex;
    align-items: center;
    overflow: hidden;
    color: var(--fg);
    font-family: var(--font);
    background: var(--bg);
    border-radius: var(--r);
    line-height: 1.2;
    -webkit-font-smoothing: antialiased;
    user-select: none;
    cursor: default;
  }
  .toast * { box-sizing: border-box; }
  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: calc(var(--h) * 0.02);
  }
  .title, .name, .description, .meta {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .toast-icon {
    flex: none;
    display: grid;
    place-items: center;
    overflow: hidden;
  }
  .toast-icon img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .glyph { width: 62%; height: 62%; display: block; }
  .meta { font-size: calc(var(--h) * 0.12); opacity: 0.7; }
  .meta .sep, .title .sep { margin: 0 0.4em; opacity: 0.6; }
  .meta .rarity { color: var(--tier); opacity: 1; }
  .toast.special .meta .rarity { font-weight: 600; }

  /* one light sweep across rare+ toasts */
  .toast.special.animate::after {
    content: "";
    position: absolute;
    inset: 0;
    pointer-events: none;
    border-radius: inherit;
    background: linear-gradient(105deg, transparent 35%, rgba(255, 255, 255, 0.28) 50%, transparent 65%);
    background-size: 250% 100%;
    background-position: 130% 0;
    animation: shine 1.3s ease-in-out 0.55s both;
  }
  .toast.ultra.animate::after { animation: shine 1.3s ease-in-out 0.55s 2 both; }
  @keyframes shine {
    from { background-position: 130% 0; }
    to { background-position: -30% 0; }
  }

  /* ---------------------------------------------------------------- xbox360 */
  .preset-xbox360 {
    padding: calc(var(--h) * 0.1);
    padding-right: calc(var(--h) * 0.35);
    gap: calc(var(--h) * 0.14);
    background:
      linear-gradient(to bottom, rgba(255, 255, 255, 0.1), rgba(255, 255, 255, 0) 55%),
      var(--bg);
    border: 1px solid rgba(255, 255, 255, 0.08);
  }
  .preset-xbox360.animate { animation: x-expand 560ms cubic-bezier(0.3, 0.8, 0.3, 1) 140ms backwards; }
  @keyframes x-expand {
    from { clip-path: inset(0 calc(100% - var(--h)) 0 0 round var(--r)); }
    to { clip-path: inset(0 0 0 0 round var(--r)); }
  }
  .preset-xbox360.animate .text { animation: in-fade 300ms ease-out 480ms backwards; }
  .preset-xbox360 .badge {
    height: 100%;
    aspect-ratio: 1;
    border-radius: 50%;
    color: #fff;
    background: radial-gradient(circle at 35% 30%, color-mix(in srgb, var(--accent) 55%, #fff), var(--accent) 45%, color-mix(in srgb, var(--accent) 55%, #000));
    box-shadow:
      0 0 0 2px color-mix(in srgb, var(--accent) 50%, #fff),
      0 0 12px 2px color-mix(in srgb, var(--accent) 70%, transparent);
  }
  .preset-xbox360.animate .badge { animation: badge-pop 420ms cubic-bezier(0.2, 0.9, 0.3, 1.4) backwards; }
  @keyframes badge-pop { from { transform: scale(0.3); opacity: 0; } to { transform: none; opacity: 1; } }
  .preset-xbox360 .badge img { border-radius: 50%; }
  .preset-xbox360 .title { font-size: calc(var(--h) * 0.155); opacity: 0.85; }
  .preset-xbox360 .name { font-size: calc(var(--h) * 0.2); font-weight: 600; }
  .preset-xbox360 .name .points { color: var(--fg); }
  .preset-xbox360 .description { font-size: calc(var(--h) * 0.13); opacity: 0.7; }

  /* ---------------------------------------------------------------- steam */
  .preset-steam {
    padding: calc(var(--h) * 0.12);
    gap: calc(var(--h) * 0.14);
    background:
      linear-gradient(to bottom, rgba(120, 160, 200, 0.16), rgba(0, 0, 0, 0.12)),
      var(--bg);
    border: 1px solid rgba(160, 190, 220, 0.18);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.06);
  }
  .preset-steam .toast-icon {
    height: 100%;
    aspect-ratio: 1;
    border-radius: min(4px, var(--r));
    color: var(--fg);
    background: rgba(0, 0, 0, 0.3);
    box-shadow: 0 0 0 1px rgba(0, 0, 0, 0.35);
  }
  .preset-steam .title { font-size: calc(var(--h) * 0.13); color: color-mix(in srgb, var(--fg) 70%, transparent); }
  .preset-steam .name { font-size: calc(var(--h) * 0.17); font-weight: 600; }
  .preset-steam .description { font-size: calc(var(--h) * 0.125); color: color-mix(in srgb, var(--fg) 65%, transparent); }
  .preset-steam.special .name { color: color-mix(in srgb, var(--tier) 45%, var(--fg)); }

  /* ---------------------------------------------------------------- ps3 */
  .preset-ps3 {
    padding: calc(var(--h) * 0.12) calc(var(--h) * 0.18);
    gap: calc(var(--h) * 0.14);
    background:
      linear-gradient(to bottom, rgba(255, 255, 255, 0.12), rgba(255, 255, 255, 0) 60%),
      var(--bg);
    border: 1px solid rgba(255, 255, 255, 0.35);
  }
  .preset-ps3 .toast-icon {
    height: 100%;
    aspect-ratio: 1;
    border-radius: min(3px, var(--r));
    color: var(--trophy);
  }
  .preset-ps3 .trophy-big { width: 100%; height: 100%; display: grid; place-items: center; }
  .preset-ps3 .trophy-big .glyph { width: 88%; height: 88%; filter: drop-shadow(0 1px 1px rgba(0, 0, 0, 0.6)); }
  .preset-ps3 .title { font-size: calc(var(--h) * 0.15); opacity: 0.85; }
  .preset-ps3 .name { font-size: calc(var(--h) * 0.18); font-weight: 600; display: flex; align-items: center; gap: 0.35em; }
  .preset-ps3 .name > span:last-child { overflow: hidden; text-overflow: ellipsis; }
  .preset-ps3 .description { font-size: calc(var(--h) * 0.12); opacity: 0.7; }
  .trophy-small { flex: none; display: inline-grid; width: 1.05em; height: 1.05em; color: var(--trophy); vertical-align: -0.15em; }
  .trophy-small .glyph { width: 100%; height: 100%; filter: drop-shadow(0 0 1px rgba(0, 0, 0, 0.7)); }

  /* ---------------------------------------------------------------- ps5 */
  .preset-ps5 {
    padding: calc(var(--h) * 0.12);
    gap: calc(var(--h) * 0.15);
    background: var(--bg);
  }
  .preset-ps5 .toast-icon {
    height: 100%;
    aspect-ratio: 1;
    border-radius: min(10px, var(--r));
    color: var(--trophy);
    background: rgba(255, 255, 255, 0.08);
  }
  .preset-ps5 .title { font-size: calc(var(--h) * 0.12); display: flex; align-items: center; gap: 0.3em; opacity: 0.85; }
  .preset-ps5 .title .sep { margin: 0 0.1em; }
  .preset-ps5 .tier { color: var(--tier); font-weight: 600; }
  .preset-ps5 .name { font-size: calc(var(--h) * 0.18); font-weight: 600; }
  .preset-ps5 .description { font-size: calc(var(--h) * 0.12); opacity: 0.7; }
  .progress-row { display: flex; align-items: center; gap: 0.6em; font-size: calc(var(--h) * 0.11); }
  .progress-row .progress { opacity: 0.75; }
  .progress-bar {
    flex: 1;
    height: max(3px, calc(var(--h) * 0.04));
    border-radius: 99px;
    background: rgba(255, 255, 255, 0.15);
    overflow: hidden;
  }
  .progress-fill {
    height: 100%;
    width: var(--progress);
    border-radius: inherit;
    background: var(--accent);
  }
  .preset-ps5.animate .progress-fill { animation: fill 900ms cubic-bezier(0.3, 0.8, 0.3, 1) 350ms backwards; }
  @keyframes fill { from { width: 0; } }

  /* ---------------------------------------------------------------- minimal */
  .preset-minimal {
    padding: calc(var(--h) * 0.14);
    gap: calc(var(--h) * 0.14);
    background: var(--bg);
    border-left: 3px solid var(--accent);
  }
  .preset-minimal .toast-icon {
    height: 100%;
    aspect-ratio: 1;
    border-radius: min(8px, var(--r));
    color: var(--accent);
  }
  .preset-minimal .name { font-size: calc(var(--h) * 0.19); font-weight: 600; }
  .preset-minimal .title { font-size: calc(var(--h) * 0.13); opacity: 0.7; }
  .preset-minimal .description { font-size: calc(var(--h) * 0.12); opacity: 0.6; }

  /* ---------------------------------------------------------------- retro */
  .preset-retro {
    --px: max(3px, calc(var(--h) * 0.04));
    border-radius: 0;
    padding: calc(var(--px) * 3);
    gap: calc(var(--px) * 3);
    background: var(--bg);
    box-shadow:
      inset 0 0 0 var(--px) var(--accent),
      inset 0 0 0 calc(var(--px) * 2) rgba(0, 0, 0, 0.55);
    clip-path: polygon(
      0 var(--px), var(--px) var(--px), var(--px) 0,
      calc(100% - var(--px)) 0, calc(100% - var(--px)) var(--px), 100% var(--px),
      100% calc(100% - var(--px)), calc(100% - var(--px)) calc(100% - var(--px)), calc(100% - var(--px)) 100%,
      var(--px) 100%, var(--px) calc(100% - var(--px)), 0 calc(100% - var(--px))
    );
    image-rendering: pixelated;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    text-shadow: 2px 2px 0 rgba(0, 0, 0, 0.75);
  }
  .preset-retro.glow, .preset-retro.glow.ultra {
    box-shadow:
      inset 0 0 0 var(--px) var(--tier),
      inset 0 0 0 calc(var(--px) * 2) rgba(0, 0, 0, 0.55),
      inset 0 0 calc(var(--px) * 6) color-mix(in srgb, var(--tier) 45%, transparent);
  }
  .preset-retro.glow.animate { animation: blink 0.5s steps(2, jump-none) 0.4s 4; }
  @keyframes blink { from { filter: none; } to { filter: brightness(1.35); } }
  .preset-retro.special.animate::after { display: none; }
  .preset-retro .toast-icon {
    height: 100%;
    aspect-ratio: 1;
    color: var(--accent);
    background: rgba(0, 0, 0, 0.35);
    box-shadow: inset 0 0 0 var(--px) rgba(255, 255, 255, 0.15);
    padding: var(--px);
  }
  .preset-retro .toast-icon img, .preset-retro .glyph { image-rendering: pixelated; shape-rendering: crispEdges; }
  .preset-retro .title { font-size: calc(var(--h) * 0.13); color: var(--accent); font-weight: 700; }
  .preset-retro.special .title { color: var(--tier); }
  .preset-retro .name { font-size: calc(var(--h) * 0.17); font-weight: 700; }
  .preset-retro .description, .preset-retro .meta { font-size: calc(var(--h) * 0.105); opacity: 0.75; text-transform: none; }
  .preset-retro .points {
    flex: none;
    align-self: center;
    font-size: calc(var(--h) * 0.17);
    font-weight: 700;
    color: var(--accent);
  }

  /* keep text clear of large (pill) corner radii */
  .toast:not(.preset-custom):not(.preset-retro) {
    padding-right: max(calc(var(--h) * 0.14), calc(var(--r) * 0.5));
  }

  /* ---------------------------------------------------------------- custom */
  .preset-custom { display: block; }
  .preset-custom .custom-body { width: 100%; height: 100%; }
</style>
