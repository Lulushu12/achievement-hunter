<script lang="ts">
  import { settings } from "$lib/stores/settings.svelte";
  import ColorInput from "../../components/ColorInput.svelte";
  import Icon from "../../components/Icon.svelte";
  import RangeInput from "../../components/RangeInput.svelte";
  import SettingRow from "../../components/SettingRow.svelte";
  import Toggle from "../../components/Toggle.svelte";

  const ui = $derived(settings.value.ui);
  const ACCENTS = ["#e94560", "#ff7a45", "#f2c14e", "#7fba00", "#2ecc71", "#1db9c3", "#3d8bfd", "#7c5cff", "#c85ce0", "#9aa0ad"];
</script>

<section class="card">
  <div class="card-title">Theme</div>
  <SettingRow label="Colour scheme">
    <div class="segmented" role="group" aria-label="Colour scheme">
      <button aria-pressed={ui.theme === "dark"} onclick={() => (ui.theme = "dark")}><Icon name="moon" size={14} />Dark</button>
      <button aria-pressed={ui.theme === "light"} onclick={() => (ui.theme = "light")}><Icon name="sun" size={14} />Light</button>
      <button aria-pressed={ui.theme === "system"} onclick={() => (ui.theme = "system")}><Icon name="monitor" size={14} />System</button>
    </div>
  </SettingRow>
  <SettingRow label="Accent colour" hint="Used for highlights, progress bars and the activity heatmap.">
    <ColorInput bind:value={ui.accent} label="Accent colour" swatches={ACCENTS} />
  </SettingRow>
  <SettingRow label="Density" hint="Compact fits more rows on screen.">
    <div class="segmented" role="group" aria-label="Density">
      <button aria-pressed={ui.density === "comfortable"} onclick={() => (ui.density = "comfortable")}>Comfortable</button>
      <button aria-pressed={ui.density === "compact"} onclick={() => (ui.density = "compact")}>Compact</button>
    </div>
  </SettingRow>
  <SettingRow label="Text size">
    <RangeInput bind:value={ui.fontScale} min={0.8} max={1.4} step={0.05} label="Text size" format={(v) => `${Math.round(v * 100)}%`} />
  </SettingRow>
  <SettingRow label="Library card size" hint="Also adjustable with the slider in the library toolbar.">
    <RangeInput bind:value={ui.cardSize} min={140} max={340} step={10} label="Card size" format={(v) => `${v}px`} />
  </SettingRow>
</section>

<section class="card">
  <div class="card-title">Achievements</div>
  <SettingRow label="Locked achievements" hint="How locked achievements appear on game pages.">
    <div class="segmented" role="group" aria-label="Locked achievements">
      <button aria-pressed={ui.lockedStyle === "dim"} onclick={() => (ui.lockedStyle = "dim")}>Dimmed</button>
      <button aria-pressed={ui.lockedStyle === "show"} onclick={() => (ui.lockedStyle = "show")}>Normal</button>
      <button aria-pressed={ui.lockedStyle === "hide"} onclick={() => (ui.lockedStyle = "hide")}>Hidden</button>
    </div>
  </SettingRow>
  <SettingRow label="Reveal secret achievements" hint="Show names and descriptions of secret achievements before you unlock them. Otherwise click one to reveal it.">
    <Toggle bind:checked={ui.revealHidden} label="Reveal secret achievements" />
  </SettingRow>
  <SettingRow label="Show rarity" hint="Global unlock percentage, coloured by rarity tier (tiers are set under Notifications).">
    <Toggle bind:checked={ui.showRarity} label="Show rarity" />
  </SettingRow>
  <SettingRow label="Show points" hint="Gamerscore-style points where the list provides them.">
    <Toggle bind:checked={ui.showPoints} label="Show points" />
  </SettingRow>
</section>

<section class="card">
  <div class="card-title"><Icon name="code" size={16} />Custom CSS</div>
  <p class="muted small">
    Injected into this window live. Override any CSS variable, e.g. <code class="mono">:root {"{"} --r-lg: 4px; --bg: #000; {"}"}</code>
  </p>
  <textarea class="textarea code css" rows="8" spellcheck="false" bind:value={ui.customCss} placeholder={":root {\n  --accent: #00c8ff;\n}\n.gcard { border-radius: 0; }"}></textarea>
</section>

<style>
  .css {
    width: 100%;
    margin-top: 0.6rem;
  }
</style>
