<script lang="ts">
  import { PRESETS, type PresetInfo } from "$lib/notificationPresets";
  import type { NotificationTheme } from "$lib/types";
  import Toast from "../../../../overlay/Toast.svelte";
  import { sampleEvent } from "../../../../overlay/sample";

  let {
    theme,
    applyLook = $bindable(true),
    onpick,
  }: { theme: NotificationTheme; applyLook?: boolean; onpick: (p: PresetInfo) => void } = $props();

  const CARD_W = 210;
  const sample = sampleEvent("rare");

  function previewTheme(p: PresetInfo): NotificationTheme {
    return { ...theme, ...(applyLook ? p.look : {}), preset: p.id, scale: 1 };
  }
</script>

<div class="gallery">
  {#each PRESETS as p (p.id)}
    {@const t = previewTheme(p)}
    {@const f = Math.min(1, (CARD_W - 16) / Math.max(1, t.width))}
    <button
      type="button"
      class="preset"
      class:on={theme.preset === p.id}
      aria-pressed={theme.preset === p.id}
      onclick={() => onpick(p)}
    >
      <span class="stage" style:height="{Math.max(40, t.height * f) + 16}px">
        <span class="thumb" style:width="{t.width}px" style:height="{t.height}px" style:transform="scale({f})">
          <Toast event={sample} theme={t} animate={false} />
        </span>
      </span>
      <span class="lbl">{p.label}</span>
    </button>
  {/each}
</div>
<label class="row small muted apply">
  <input type="checkbox" bind:checked={applyLook} />
  Also apply the preset's colours, size, font, animation &amp; position when picking one
</label>

<style>
  .gallery {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(210px, 1fr));
    gap: 0.6rem;
  }
  .preset {
    display: flex;
    flex-direction: column;
    border: 1px solid var(--border);
    border-radius: var(--r);
    background: var(--bg-elev);
    padding: 0;
    cursor: pointer;
    overflow: hidden;
    color: var(--text);
    font: inherit;
    transition: border-color 0.15s, transform 0.15s;
  }
  .preset:hover {
    border-color: var(--border-strong);
    transform: translateY(-1px);
  }
  .preset.on {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
  }
  .stage {
    position: relative;
    display: block;
    width: 100%;
    overflow: hidden;
    background:
      radial-gradient(circle at 30% 20%, rgb(255 255 255 / 0.06), transparent 60%),
      linear-gradient(135deg, #20283a, #0d1018);
    pointer-events: none;
  }
  .thumb {
    position: absolute;
    left: 8px;
    top: 8px;
    transform-origin: top left;
    display: block;
  }
  .lbl {
    padding: 0.45rem 0.7rem;
    font-size: 0.85rem;
    font-weight: 600;
    text-align: left;
    border-top: 1px solid var(--border);
  }
  .preset.on .lbl {
    color: var(--accent-strong);
  }
  .apply {
    gap: 0.4rem;
    margin-top: 0.6rem;
    cursor: pointer;
  }
</style>
