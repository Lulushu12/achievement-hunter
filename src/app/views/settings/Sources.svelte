<script lang="ts">
  import { settings } from "$lib/stores/settings.svelte";
  import Icon from "../../components/Icon.svelte";
  import SecretInput from "../../components/SecretInput.svelte";
  import SettingRow from "../../components/SettingRow.svelte";
  import Toggle from "../../components/Toggle.svelte";

  const src = $derived(settings.value.sources);

  const LANGS = [
    ["english", "English"], ["french", "Français"], ["german", "Deutsch"], ["spanish", "Español (España)"],
    ["latam", "Español (Latinoamérica)"], ["italian", "Italiano"], ["portuguese", "Português"],
    ["brazilian", "Português (Brasil)"], ["polish", "Polski"], ["russian", "Русский"], ["ukrainian", "Українська"],
    ["romanian", "Română"], ["czech", "Čeština"], ["hungarian", "Magyar"], ["dutch", "Nederlands"],
    ["swedish", "Svenska"], ["danish", "Dansk"], ["norwegian", "Norsk"], ["finnish", "Suomi"], ["turkish", "Türkçe"],
    ["greek", "Ελληνικά"], ["japanese", "日本語"], ["koreana", "한국어"], ["schinese", "简体中文"],
    ["tchinese", "繁體中文"], ["thai", "ไทย"], ["vietnamese", "Tiếng Việt"],
  ];
</script>

<section class="card">
  <div class="card-title">List sources</div>
  <SettingRow label="Steam" hint="Steam Community achievement lists (and the local Steam cache, which works offline).">
    <Toggle bind:checked={src.steam} label="Steam" />
  </SettingRow>
  <SettingRow label="Exophase" hint="Xbox 360, Xbox One/Series, Games for Windows Live, PS3/PS4/PS5/Vita and more.">
    <Toggle bind:checked={src.exophase} label="Exophase" />
  </SettingRow>
  <SettingRow label="RetroAchievements" hint="Retro console sets. Needs a RetroAchievements username and web API key (below).">
    <Toggle bind:checked={src.retroachievements} label="RetroAchievements" />
  </SettingRow>
  <SettingRow label="Language" hint="Language for Steam achievement names and descriptions.">
    <select class="select" bind:value={src.language} aria-label="Language">
      {#each LANGS as [id, label] (id)}<option value={id}>{label}</option>{/each}
      {#if !LANGS.some(([id]) => id === src.language)}<option value={src.language}>{src.language}</option>{/if}
    </select>
  </SettingRow>
</section>

<section class="card">
  <div class="card-title">Fetching</div>
  <SettingRow label="Fetch Steam lists automatically" hint="As soon as a game's Steam appid is known (discovery, edit, emulator unlock).">
    <Toggle bind:checked={src.autoFetch} label="Fetch Steam lists automatically" />
  </SettingRow>
  <SettingRow label="Cache images locally" hint="Download icons and covers so everything works offline — even when the source site is gone.">
    <Toggle bind:checked={src.cacheImages} label="Cache images locally" />
  </SettingRow>
  <SettingRow label="Delay between requests" hint="Be polite to the sites we fetch from. Minimum time between two requests to the same host.">
    <div class="row" style="gap: 0.4rem">
      <input class="input" type="number" min="0" max="10000" step="100" bind:value={src.requestDelayMs} aria-label="Request delay in milliseconds" />
      <span class="faint small">ms</span>
    </div>
  </SettingRow>
</section>

<section class="card">
  <div class="card-title"><Icon name="key" size={16} />API keys</div>
  <p class="muted small keys-note">Keys are stored locally in your settings and only sent to the service they belong to.</p>
  <SettingRow label="Steam Web API key" hint="Optional. Enables exact schema fetches (GetSchemaForGame) instead of scraping community pages — more reliable names, icons and hidden-achievement descriptions. Get one at steamcommunity.com/dev/apikey." stacked>
    <SecretInput bind:value={src.steamApiKey} label="Steam Web API key" placeholder="32-character key" />
  </SettingRow>
  <SettingRow label="RetroAchievements username" hint="Your RetroAchievements account name." stacked>
    <input class="input" style="max-width: 20rem" bind:value={src.raUsername} aria-label="RetroAchievements username" autocomplete="off" />
  </SettingRow>
  <SettingRow label="RetroAchievements web API key" hint="Required for RetroAchievements lists. Find it under Settings → Keys on retroachievements.org." stacked>
    <SecretInput bind:value={src.raApiKey} label="RetroAchievements web API key" />
  </SettingRow>
</section>

<style>
  .keys-note {
    margin-top: -0.4rem;
  }
</style>
