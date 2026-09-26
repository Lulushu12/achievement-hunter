<script lang="ts">
  import { onDestroy } from "svelte";
  import { api } from "$lib/api";
  import { TIER_KEYS, DEFAULT_TIER_STYLES } from "$lib/defaults";
  import { errMsg } from "$lib/format";
  import { DEFAULT_TEMPLATE, FONT_CHOICES, TEMPLATE_PLACEHOLDERS, type PresetInfo } from "$lib/notificationPresets";
  import { settings } from "$lib/stores/settings.svelte";
  import { notify } from "$lib/stores/ui.svelte";
  import type { NotificationTheme } from "$lib/types";
  import Toast from "../../../overlay/Toast.svelte";
  import { sampleEvent, sampleInfo, type SampleKind } from "../../../overlay/sample";
  import { playSound } from "../../../overlay/sound";
  import ColorInput from "../../components/ColorInput.svelte";
  import Icon from "../../components/Icon.svelte";
  import RangeInput from "../../components/RangeInput.svelte";
  import SettingRow from "../../components/SettingRow.svelte";
  import Toggle from "../../components/Toggle.svelte";
  import PositionPicker from "./notif/PositionPicker.svelte";
  import PresetGallery from "./notif/PresetGallery.svelte";
  import SoundField from "./notif/SoundField.svelte";

  type Kind = SampleKind | "info";
  const n = $derived(settings.value.notification);

  let kind = $state<Kind>("unlock");
  let playKey = $state(0);
  let animate = $state(true);
  let leaving = $state(false);
  let visible = $state(true);
  let applyLook = $state(true);
  let stageW = $state(600);
  let sending = $state(false);
  let timers: ReturnType<typeof setTimeout>[] = [];
  let templateEl = $state<HTMLTextAreaElement>();
  let stageEl = $state<HTMLDivElement>();
  let stageInView = $state(true);
  let miniHidden = $state(false);

  $effect(() => {
    if (!stageEl) return;
    const io = new IntersectionObserver(([e]) => (stageInView = e.isIntersecting), { threshold: 0.15 });
    io.observe(stageEl);
    return () => io.disconnect();
  });

  const KINDS: { id: Kind; label: string; tier: string }[] = [
    { id: "unlock", label: "Common", tier: "common" },
    { id: "rare", label: "Rare", tier: "rare" },
    { id: "ultra_rare", label: "Ultra rare", tier: "ultra_rare" },
    { id: "completion", label: "Completion", tier: "completion" },
    { id: "info", label: "Now tracking", tier: "info" },
  ];

  const event = $derived(kind === "info" ? undefined : sampleEvent(kind));
  const info = $derived(kind === "info" ? sampleInfo() : undefined);
  const tierOf = (k: Kind) => KINDS.find((x) => x.id === k)?.tier ?? "common";

  const natW = $derived(Math.max(1, n.width) * (n.scale || 1));
  const natH = $derived(Math.max(1, n.height) * (n.scale || 1));
  const fit = $derived(Math.min(1, (stageW - 48) / natW));
  const miniFit = $derived(Math.min(1, 340 / natW, 140 / natH));

  function clearTimers() {
    timers.forEach(clearTimeout);
    timers = [];
  }
  onDestroy(clearTimers);

  function replay(withSound = true) {
    clearTimers();
    leaving = false;
    visible = true;
    animate = true;
    playKey++;
    if (withSound) play(tierOf(kind));
    timers.push(
      setTimeout(() => (leaving = true), Math.max(500, n.durationMs)),
      setTimeout(() => (visible = false), Math.max(500, n.durationMs) + 450),
      setTimeout(() => {
        animate = false;
        leaving = false;
        visible = true;
        playKey++;
      }, Math.max(500, n.durationMs) + 1100),
    );
  }

  function selectKind(k: Kind) {
    kind = k;
    replay(false);
  }

  async function play(tier: string) {
    try {
      await playSound($state.snapshot(n) as NotificationTheme, tier);
    } catch (e) {
      notify.error("Couldn't play sound", errMsg(e));
    }
  }

  async function sendTest() {
    sending = true;
    try {
      await api.testNotification(kind);
      notify.ok("Test sent to the overlay", "It appears on top of your games — check the configured monitor.");
    } catch (e) {
      notify.error("Couldn't send a test notification", errMsg(e));
    }
    sending = false;
  }

  function pickPreset(p: PresetInfo) {
    n.preset = p.id;
    if (applyLook) Object.assign(n, p.look);
    replay(false);
  }

  const tiersValid = $derived(n.tierUltraRareBelow < n.tierRareBelow && n.tierRareBelow < n.tierUncommonBelow);

  const fontIsPreset = $derived(FONT_CHOICES.some((f) => f.value === n.fontFamily));

  function tier(key: string) {
    return n.tierStyles[key] ?? DEFAULT_TIER_STYLES[key];
  }

  function setTier(key: string, patch: Partial<(typeof DEFAULT_TIER_STYLES)[string]>) {
    n.tierStyles = { ...n.tierStyles, [key]: { ...tier(key), ...patch } };
  }

  function useTemplate(on: boolean) {
    if (on) {
      if (!n.customTemplate?.trim()) n.customTemplate = DEFAULT_TEMPLATE;
      n.preset = "custom";
    } else {
      n.customTemplate = null;
      if (n.preset === "custom") n.preset = "xbox360";
    }
  }

  function insertPlaceholder(p: string) {
    const token = `{{${p}}}`;
    const el = templateEl;
    const cur = n.customTemplate ?? "";
    if (!el) {
      n.customTemplate = cur + token;
      return;
    }
    const s = el.selectionStart ?? cur.length;
    const e = el.selectionEnd ?? cur.length;
    n.customTemplate = cur.slice(0, s) + token + cur.slice(e);
    requestAnimationFrame(() => {
      el.focus();
      el.setSelectionRange(s + token.length, s + token.length);
    });
  }

  const posAlign = $derived.by(() => {
    const [v, h] = n.position.split("-");
    return {
      justify: h === "left" ? "flex-start" : h === "right" ? "flex-end" : "center",
      align: v === "top" ? "flex-start" : "flex-end",
    };
  });

  const CSS_HOOKS = ".toast[data-preset][data-tier][data-kind], .toast-icon, .title, .name, .description, .meta, .game, .points, .rarity, .progress, .progress-bar, .progress-fill, .tier";
</script>

<section class="card designer">
  <div class="dz-head">
    <div class="row">
      <Toggle bind:checked={n.enabled} label="Enable in-game notifications" />
      <div>
        <div class="label">In-game notifications</div>
        <div class="faint small">{n.enabled ? "Toasts pop up over your games when you unlock something." : "Turned off — unlocks are still recorded."}</div>
      </div>
    </div>
    <span class="spacer"></span>
    <button class="btn" onclick={sendTest} disabled={sending || !n.enabled} title="Show the selected sample on the real overlay">
      <Icon name="send" size={15} />Send test to overlay
    </button>
  </div>

  <div class="stage" bind:this={stageEl} bind:clientWidth={stageW} class:disabled={!n.enabled}>
    <div class="stage-inner" style:justify-content={posAlign.justify} style:align-items={posAlign.align}>
      <div class="fit" style:width="{natW * fit}px" style:height="{natH * fit}px">
        <div class="fit-inner" style:transform="scale({fit})" style:width="{natW}px" style:height="{natH}px">
          {#if visible}
            {#key playKey}
              <Toast {event} {info} theme={n} {animate} {leaving} />
            {/key}
          {/if}
        </div>
      </div>
    </div>
    <div class="stage-tag faint tiny">
      Preview · {n.position.replace("-", " ")}{#if fit < 1} · shown at {Math.round(fit * 100)}%{/if}
    </div>
  </div>

  <div class="stage-bar">
    <div class="segmented" role="group" aria-label="Sample">
      {#each KINDS as k (k.id)}
        <button aria-pressed={kind === k.id} onclick={() => selectKind(k.id)}>{k.label}</button>
      {/each}
    </div>
    <span class="spacer"></span>
    <button class="btn" onclick={() => replay(true)}><Icon name="play" size={14} />Replay animation</button>
    <button class="btn ghost" onclick={() => play(tierOf(kind))} disabled={!n.soundEnabled} title="Play this tier's sound">
      <Icon name="volume" size={15} />Sound
    </button>
  </div>
</section>

{#if !stageInView && !miniHidden}
  <div class="mini" aria-label="Live preview">
    <div class="mini-head faint tiny">
      Live preview
      <span class="spacer"></span>
      <button class="btn ghost icon sm" onclick={() => stageEl?.scrollIntoView({ behavior: "smooth", block: "center" })} aria-label="Scroll to the big preview" title="Back to the big preview">
        <Icon name="chevron-down" size={14} class="flip-up" />
      </button>
      <button class="btn ghost icon sm" onclick={() => (miniHidden = true)} aria-label="Hide live preview" title="Hide">
        <Icon name="x" size={14} />
      </button>
    </div>
    <div class="mini-fit" style:width="{natW * miniFit}px" style:height="{natH * miniFit}px">
      <div class="fit-inner" style:transform="scale({miniFit})" style:width="{natW}px" style:height="{natH}px">
        <Toast {event} {info} theme={n} animate={false} />
      </div>
    </div>
  </div>
{/if}

<section class="card">
  <div class="card-title"><Icon name="layers" size={16} />Presets</div>
  <PresetGallery theme={n} bind:applyLook onpick={pickPreset} />
</section>

<div class="two-col">
  <section class="card">
    <div class="card-title"><Icon name="monitor" size={16} />Placement &amp; size</div>
    <SettingRow label="Position">
      <PositionPicker bind:value={n.position} />
    </SettingRow>
    <SettingRow label="Offset" hint="Distance from the screen edge in pixels (X, Y).">
      <input class="input" type="number" step="4" bind:value={n.offsetX} aria-label="Horizontal offset" />
      <input class="input" type="number" step="4" bind:value={n.offsetY} aria-label="Vertical offset" />
    </SettingRow>
    <SettingRow label="Monitor" hint="Leave empty for the primary monitor.">
      <input
        class="input"
        style="width: 12rem"
        placeholder="Primary monitor"
        value={n.monitor ?? ""}
        onchange={(e) => (n.monitor = e.currentTarget.value.trim() || null)}
        aria-label="Monitor name"
      />
    </SettingRow>
    <SettingRow label="Width"><RangeInput bind:value={n.width} min={200} max={900} step={10} label="Width" format={(v) => `${v}px`} /></SettingRow>
    <SettingRow label="Height"><RangeInput bind:value={n.height} min={40} max={260} step={2} label="Height" format={(v) => `${v}px`} /></SettingRow>
    <SettingRow label="Scale" hint="Scales everything, e.g. for 4K screens.">
      <RangeInput bind:value={n.scale} min={0.5} max={3} step={0.05} label="Scale" format={(v) => `${Math.round(v * 100)}%`} />
    </SettingRow>
  </section>

  <section class="card">
    <div class="card-title"><Icon name="clock" size={16} />Timing &amp; animation</div>
    <SettingRow label="Animation">
      <div class="segmented" role="group" aria-label="Animation">
        {#each ["slide", "fade", "pop", "none"] as a (a)}
          <button aria-pressed={n.animation === a} onclick={() => { n.animation = a as NotificationTheme["animation"]; replay(false); }}>
            {a[0].toUpperCase() + a.slice(1)}
          </button>
        {/each}
      </div>
    </SettingRow>
    <SettingRow label="Duration" hint="How long each toast stays on screen.">
      <RangeInput bind:value={n.durationMs} min={1500} max={20000} step={500} label="Duration" format={(v) => `${(v / 1000).toFixed(1)}s`} />
    </SettingRow>
    <SettingRow label="Gap between queued toasts" hint="When several unlock at once.">
      <RangeInput bind:value={n.queueGapMs} min={0} max={5000} step={100} label="Queue gap" format={(v) => `${v}ms`} />
    </SettingRow>
    <SettingRow label="Completion toast" hint="Extra celebration when a list hits 100%.">
      <Toggle bind:checked={n.completionToast} label="Completion toast" />
    </SettingRow>
    <SettingRow label="“Now tracking” toast" hint="Short toast when a tracked game starts.">
      <Toggle bind:checked={n.playingToast} label="Now tracking toast" />
    </SettingRow>
  </section>

  <section class="card">
    <div class="card-title"><Icon name="palette" size={16} />Style</div>
    <SettingRow label="Background"><ColorInput bind:value={n.background} label="Background colour" /></SettingRow>
    <SettingRow label="Text"><ColorInput bind:value={n.textColor} label="Text colour" /></SettingRow>
    <SettingRow label="Accent" hint="Common unlocks; rarer tiers use their own accent below.">
      <ColorInput bind:value={n.accent} label="Accent colour" />
    </SettingRow>
    <SettingRow label="Opacity">
      <RangeInput bind:value={n.opacity} min={0.2} max={1} step={0.01} label="Opacity" format={(v) => `${Math.round(v * 100)}%`} />
    </SettingRow>
    <SettingRow label="Corner radius">
      <RangeInput bind:value={n.borderRadius} min={0} max={80} step={1} label="Corner radius" format={(v) => `${v}px`} />
    </SettingRow>
    <SettingRow label="Font" stacked>
      <div class="row wrap" style="gap: 0.4rem">
        <select
          class="select"
          aria-label="Font"
          value={fontIsPreset ? n.fontFamily : "__custom"}
          onchange={(e) => {
            const v = e.currentTarget.value;
            if (v !== "__custom") n.fontFamily = v;
          }}
        >
          {#each FONT_CHOICES as f (f.value)}<option value={f.value}>{f.label}</option>{/each}
          <option value="__custom">Custom…</option>
        </select>
        <input class="input grow mono" bind:value={n.fontFamily} aria-label="CSS font-family" placeholder="CSS font-family" />
      </div>
      <span class="faint tiny">Any font installed on your system works (e.g. <span class="mono">"Segoe UI"</span>, <span class="mono">Convection</span>).</span>
    </SettingRow>
  </section>

  <section class="card">
    <div class="card-title"><Icon name="list" size={16} />Content</div>
    <SettingRow label="Achievement icon"><Toggle bind:checked={n.showIcon} label="Show icon" /></SettingRow>
    <SettingRow label="Game name"><Toggle bind:checked={n.showGameName} label="Show game name" /></SettingRow>
    <SettingRow label="Description"><Toggle bind:checked={n.showDescription} label="Show description" /></SettingRow>
    <SettingRow label="Points"><Toggle bind:checked={n.showPoints} label="Show points" /></SettingRow>
    <SettingRow label="Rarity"><Toggle bind:checked={n.showRarity} label="Show rarity" /></SettingRow>
    <SettingRow label="Progress (x / y)"><Toggle bind:checked={n.showProgress} label="Show progress" /></SettingRow>
  </section>
</div>

<section class="card">
  <div class="card-title"><Icon name="volume" size={16} />Sound</div>
  <SettingRow label="Play a sound">
    <Toggle bind:checked={n.soundEnabled} label="Play a sound" />
  </SettingRow>
  <SettingRow label="Volume">
    <RangeInput bind:value={n.volume} min={0} max={1} step={0.01} label="Volume" format={(v) => `${Math.round(v * 100)}%`} />
  </SettingRow>
  <SettingRow label="Sound file" hint="Used for every tier that doesn't set its own. Built-in sounds match the preset.">
    <SoundField bind:value={n.soundFile} fallback="Preset's built-in sound" ontest={() => play("common")} />
  </SettingRow>
</section>

<section class="card">
  <div class="card-title"><Icon name="sparkle" size={16} />Rarity tiers</div>
  <p class="muted small">
    An achievement's tier comes from its global unlock percentage. Tiers colour rarity everywhere in the app and give
    rarer toasts their own accent, glow and sound.
  </p>
  <div class="thresholds">
    <label class="field">
      <span>Uncommon below</span>
      <div class="row" style="gap: 0.3rem"><input class="input" type="number" min="0" max="100" step="0.5" bind:value={n.tierUncommonBelow} /><span class="faint">%</span></div>
    </label>
    <label class="field">
      <span>Rare below</span>
      <div class="row" style="gap: 0.3rem"><input class="input" type="number" min="0" max="100" step="0.5" bind:value={n.tierRareBelow} /><span class="faint">%</span></div>
    </label>
    <label class="field">
      <span>Ultra rare below</span>
      <div class="row" style="gap: 0.3rem"><input class="input" type="number" min="0" max="100" step="0.1" bind:value={n.tierUltraRareBelow} /><span class="faint">%</span></div>
    </label>
  </div>
  {#if !tiersValid}
    <div class="error-box small"><Icon name="alert" size={15} />Thresholds should decrease: uncommon &gt; rare &gt; ultra rare.</div>
  {/if}
  <table class="table tiers">
    <thead>
      <tr><th>Tier</th><th>Label</th><th>Accent</th><th>Glow</th><th>Sound</th></tr>
    </thead>
    <tbody>
      {#each TIER_KEYS as key (key)}
        {@const t = tier(key)}
        <tr>
          <td>
            <span class="tier-name" style:--t={t.accent}><span class="gem"></span>{key === "ultra_rare" ? "Ultra rare" : key[0].toUpperCase() + key.slice(1)}</span>
            <div class="faint tiny">
              {#if key === "common"}≥ {n.tierUncommonBelow}%
              {:else if key === "uncommon"}{n.tierRareBelow}–{n.tierUncommonBelow}%
              {:else if key === "rare"}{n.tierUltraRareBelow}–{n.tierRareBelow}%
              {:else if key === "ultra_rare"}&lt; {n.tierUltraRareBelow}%
              {:else}100% of a list{/if}
            </div>
          </td>
          <td><input class="input lbl" value={t.label} onchange={(e) => setTier(key, { label: e.currentTarget.value })} aria-label="{key} label" /></td>
          <td>
            <label class="swatch" style:background={t.accent}>
              <input type="color" value={/^#[0-9a-f]{6}$/i.test(t.accent) ? t.accent : "#ffffff"} oninput={(e) => setTier(key, { accent: e.currentTarget.value })} aria-label="{key} accent" />
            </label>
          </td>
          <td><Toggle checked={t.glow} label="{key} glow" onchange={(v) => setTier(key, { glow: v })} /></td>
          <td>
            <SoundField
              fallback="Main sound"
              ontest={() => play(key)}
              bind:value={
                () => t.sound,
                (v) => setTier(key, { sound: v })
              }
            />
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
</section>

<section class="card">
  <div class="card-title"><Icon name="code" size={16} />Advanced</div>
  <SettingRow label="Custom CSS" hint="Applied inside the toast only. Hooks: {CSS_HOOKS}" stacked>
    <textarea class="textarea code full" rows="7" spellcheck="false" bind:value={n.customCss} placeholder={".toast { box-shadow: 0 0 30px #0f0; }\n.toast[data-tier=\"ultra_rare\"] .name { color: gold; }"}></textarea>
  </SettingRow>
  <SettingRow label="Custom HTML template" hint="Replaces the preset's layout entirely (selects the Custom preset). Values are HTML-escaped." stacked>
    <div class="row">
      <Toggle checked={n.preset === "custom" && !!n.customTemplate} label="Use custom HTML template" onchange={useTemplate} />
      <span class="small">{n.preset === "custom" && n.customTemplate ? "Using your template" : "Using the preset layout"}</span>
    </div>
    {#if n.customTemplate != null}
      <div class="ph-list">
        <span class="faint tiny">Insert:</span>
        {#each TEMPLATE_PLACEHOLDERS as p (p)}
          <button type="button" class="chip ph" onclick={() => insertPlaceholder(p)}>{`{{${p}}}`}</button>
        {/each}
      </div>
      <textarea
        class="textarea code full"
        rows="10"
        spellcheck="false"
        bind:this={templateEl}
        value={n.customTemplate}
        oninput={(e) => (n.customTemplate = e.currentTarget.value)}
        aria-label="Custom HTML template"
      ></textarea>
      <div class="row">
        <button class="btn sm ghost" onclick={() => (n.customTemplate = DEFAULT_TEMPLATE)}>Restore example template</button>
      </div>
    {/if}
  </SettingRow>
</section>

<style>
  .designer {
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
  }
  .dz-head {
    display: flex;
    align-items: center;
    gap: 0.8rem;
  }
  .dz-head .row {
    gap: 0.8rem;
  }
  .label {
    font-weight: 600;
  }
  .stage {
    position: relative;
    height: 320px;
    border-radius: var(--r);
    overflow: hidden;
    background:
      radial-gradient(ellipse at 20% 10%, rgb(120 160 255 / 0.18), transparent 55%),
      radial-gradient(ellipse at 85% 90%, rgb(255 120 80 / 0.14), transparent 55%),
      linear-gradient(160deg, #1b2335 0%, #0b0e15 60%, #141a10 100%);
    border: 1px solid var(--border);
  }
  .stage::before {
    content: "";
    position: absolute;
    inset: 0;
    background-image:
      linear-gradient(rgb(255 255 255 / 0.03) 1px, transparent 1px),
      linear-gradient(90deg, rgb(255 255 255 / 0.03) 1px, transparent 1px);
    background-size: 32px 32px;
    pointer-events: none;
  }
  .stage.disabled {
    filter: grayscale(0.8) brightness(0.8);
  }
  .stage-inner {
    position: absolute;
    inset: 0;
    display: flex;
    padding: 24px;
  }
  .fit {
    position: relative;
    flex: none;
  }
  .fit-inner {
    position: absolute;
    left: 0;
    top: 0;
    transform-origin: top left;
  }
  .mini {
    position: fixed;
    right: 1.2rem;
    bottom: 1.2rem;
    z-index: 50;
    padding: 0.4rem 0.7rem 0.8rem;
    border-radius: var(--r-lg);
    border: 1px solid var(--border-strong);
    background: linear-gradient(160deg, #1b2335 0%, #0b0e15 100%);
    box-shadow: var(--shadow);
  }
  .mini-head {
    display: flex;
    align-items: center;
    color: rgb(255 255 255 / 0.6);
    margin-bottom: 0.3rem;
  }
  .mini-fit {
    position: relative;
  }
  .mini :global(.flip-up) {
    transform: rotate(180deg);
  }
  .stage-tag {
    position: absolute;
    left: 10px;
    top: 8px;
    color: rgb(255 255 255 / 0.5);
    text-transform: capitalize;
  }
  .stage-bar {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    flex-wrap: wrap;
  }
  .two-col {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: calc(var(--gap) * 1.4);
    align-items: start;
  }
  @media (max-width: 1150px) {
    .two-col {
      grid-template-columns: 1fr;
    }
  }
  .thresholds {
    display: flex;
    gap: 1.2rem;
    flex-wrap: wrap;
    margin: 0.8rem 0;
  }
  .tiers {
    margin-top: 0.4rem;
  }
  .tier-name {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    font-weight: 600;
    color: var(--t);
  }
  .gem {
    width: 9px;
    height: 9px;
    transform: rotate(45deg);
    background: var(--t);
    border-radius: 2px;
  }
  .input.lbl {
    width: 9rem;
  }
  .swatch {
    display: block;
    position: relative;
    width: 2rem;
    height: 2rem;
    border-radius: var(--r-sm);
    border: 1px solid var(--border-strong);
    cursor: pointer;
    overflow: hidden;
  }
  .swatch input {
    position: absolute;
    inset: 0;
    opacity: 0;
    cursor: pointer;
  }
  .full {
    width: 100%;
  }
  .ph-list {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
    align-items: center;
  }
  .chip.ph {
    height: 1.6rem;
    font-family: var(--mono);
    font-size: 0.75rem;
    padding: 0 0.5rem;
  }
</style>
