<script lang="ts">
  import { settings } from "$lib/stores/settings.svelte";
  import SettingRow from "../../components/SettingRow.svelte";
  import Toggle from "../../components/Toggle.svelte";

  const g = $derived(settings.value.general);
</script>

<section class="card">
  <div class="card-title">Startup</div>
  <SettingRow label="Start with the system" hint="Launch Achievement Hunter when you log in so unlocks are always caught.">
    <Toggle bind:checked={g.autostart} label="Start with the system" />
  </SettingRow>
  <SettingRow label="Start minimized" hint="Start in the tray without opening this window.">
    <Toggle bind:checked={g.startMinimized} label="Start minimized" />
  </SettingRow>
  <SettingRow label="Close to tray" hint="Closing the window keeps detection and the overlay running in the background.">
    <Toggle bind:checked={g.closeToTray} label="Close to tray" />
  </SettingRow>
</section>

<section class="card">
  <div class="card-title">Library</div>
  <SettingRow
    label="Auto-add games with achievements"
    hint="Discovered games that already have local achievement data (Steam cache, emulator files) are added to the library automatically."
  >
    <Toggle bind:checked={g.autoAddWithAchievements} label="Auto-add games with achievements" />
  </SettingRow>
  <SettingRow
    label="Notify for backfilled unlocks"
    hint="Show toasts for unlocks found during an initial sync (e.g. when a game is first added). Usually you don't want 40 toasts at once."
  >
    <Toggle bind:checked={g.backfillNotifications} label="Notify for backfilled unlocks" />
  </SettingRow>
</section>
