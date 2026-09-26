<script lang="ts">
  import { settings } from "$lib/stores/settings.svelte";
  import PathInput from "../../components/PathInput.svelte";
  import SettingRow from "../../components/SettingRow.svelte";
  import Toggle from "../../components/Toggle.svelte";

  const sh = $derived(settings.value.sharing);
</script>

<section class="card">
  <div class="card-title">Profile</div>
  <SettingRow label="Profile name" hint="How you appear to friends.">
    <input class="input" style="width: 16rem" bind:value={sh.profileName} placeholder="Your name" aria-label="Profile name" />
  </SettingRow>
  <SettingRow label="Shared folder" hint="A folder synced with friends (Syncthing, Nextcloud, Dropbox…). Your profile goes here; theirs are read from here." stacked>
    <PathInput bind:value={sh.sharedFolder} label="Shared folder" placeholder="Not set — sharing is off" />
  </SettingRow>
  <SettingRow label="Export automatically" hint="Re-export your profile to the shared folder after every unlock.">
    <Toggle bind:checked={sh.autoExport} label="Export automatically" />
  </SettingRow>
  <SettingRow label="Show friends on game pages" hint="Small avatars on achievements your approved friends have unlocked.">
    <Toggle bind:checked={sh.showFriends} label="Show friends on game pages" />
  </SettingRow>
</section>
<p class="muted small">Manage friend requests and see your fingerprint on the <a href="#/friends">Friends</a> page.</p>
