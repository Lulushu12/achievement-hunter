import { api, events, on } from "../api";
import { DEFAULT_SETTINGS, normalizeSettings } from "../defaults";
import { errMsg } from "../format";
import type { Settings } from "../types";

type SaveStatus = "idle" | "pending" | "saving" | "saved" | "error";

class SettingsStore {
  value = $state<Settings>(structuredClone(DEFAULT_SETTINGS));
  loaded = $state(false);
  loadError = $state<string | null>(null);
  status = $state<SaveStatus>("idle");
  saveError = $state<string | null>(null);

  #lastSynced = JSON.stringify(this.value);
  #lastSent = "";
  #timer: ReturnType<typeof setTimeout> | undefined;
  #savedTimer: ReturnType<typeof setTimeout> | undefined;

  async init() {
    try {
      this.replace(await api.getSettings());
      this.loadError = null;
    } catch (e) {
      this.loadError = errMsg(e);
    }
    this.loaded = true;
    on<Settings>(events.settingsChanged, (s) => {
      // Our own save echoes back here; while local edits are in flight they win.
      if (this.status === "pending" || this.status === "saving") return;
      if (JSON.stringify(s) === this.#lastSent) return;
      this.replace(s);
    }).catch(() => {});
  }

  /** Swap in a settings document from the backend without triggering an auto-save. */
  replace(s: Settings) {
    const n = normalizeSettings(s);
    this.#lastSynced = JSON.stringify(n);
    this.value = n;
  }

  /** Called from a root $effect whenever any setting changes. */
  changed(json: string) {
    if (json === this.#lastSynced) return;
    this.status = "pending";
    clearTimeout(this.#timer);
    this.#timer = setTimeout(() => this.#save(json), 400);
  }

  async #save(json: string) {
    this.status = "saving";
    this.#lastSent = json;
    try {
      await api.saveSettings(JSON.parse(json) as Settings);
      this.#lastSynced = json;
      this.saveError = null;
      this.status = "saved";
      clearTimeout(this.#savedTimer);
      this.#savedTimer = setTimeout(() => {
        if (this.status === "saved") this.status = "idle";
      }, 1800);
    } catch (e) {
      this.saveError = errMsg(e);
      this.status = "error";
    }
  }

  async resetSection(section: keyof Settings) {
    try {
      this.replace(await api.resetSettingsSection(section));
    } catch {
      // Backend unavailable: reset locally and let auto-save push it.
      (this.value as unknown as Record<string, unknown>)[section] = structuredClone(DEFAULT_SETTINGS[section]);
    }
  }
}

export const settings = new SettingsStore();
