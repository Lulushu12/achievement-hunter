// Mirrors the Default impls in src-tauri/src/settings.rs. Used as an offline fallback and to
// fill in fields an older/partial settings document may lack.
import type { NotificationTheme, Settings, TierStyle } from "./types";

export const TIER_KEYS = ["common", "uncommon", "rare", "ultra_rare", "completion"] as const;

export const DEFAULT_TIER_STYLES: Record<string, TierStyle> = {
  common: { accent: "#c0c0c0", glow: false, sound: null, label: "Common" },
  uncommon: { accent: "#4caf50", glow: false, sound: null, label: "Uncommon" },
  rare: { accent: "#2196f3", glow: true, sound: null, label: "Rare" },
  ultra_rare: { accent: "#ffd700", glow: true, sound: null, label: "Ultra rare" },
  completion: { accent: "#e5e4e2", glow: true, sound: null, label: "Completed" },
};

export const DEFAULT_NOTIFICATION: NotificationTheme = {
  enabled: true,
  preset: "xbox360",
  position: "bottom-center",
  offsetX: 0,
  offsetY: 48,
  monitor: null,
  durationMs: 5000,
  width: 420,
  height: 96,
  scale: 1,
  animation: "slide",
  background: "#1e1e1e",
  textColor: "#ffffff",
  accent: "#7fba00",
  fontFamily: "system-ui, sans-serif",
  borderRadius: 48,
  opacity: 0.95,
  showIcon: true,
  showGameName: true,
  showDescription: true,
  showPoints: true,
  showRarity: true,
  showProgress: false,
  soundEnabled: true,
  volume: 0.6,
  soundFile: null,
  tierUncommonBelow: 50,
  tierRareBelow: 10,
  tierUltraRareBelow: 2,
  tierStyles: DEFAULT_TIER_STYLES,
  completionToast: true,
  playingToast: true,
  queueGapMs: 600,
  customCss: "",
  customTemplate: null,
};

export const DEFAULT_SETTINGS: Settings = {
  general: {
    autostart: false,
    startMinimized: false,
    closeToTray: true,
    backfillNotifications: false,
    autoAddWithAchievements: false,
  },
  ui: {
    theme: "dark",
    accent: "#e94560",
    density: "comfortable",
    libraryView: "grid",
    librarySort: "recent",
    librarySortDesc: true,
    libraryFilter: "all",
    showHiddenGames: false,
    cardSize: 220,
    achievementSort: "default",
    revealHidden: false,
    lockedStyle: "dim",
    showRarity: true,
    showPoints: true,
    fontScale: 1,
    customCss: "",
  },
  notification: DEFAULT_NOTIFICATION,
  detection: {
    steamClient: true,
    steamEmu: true,
    eaEmu: true,
    xenia: true,
    rules: true,
    processWatch: true,
    processPollSecs: 5,
    runners: { steam: true, lutris: true, heroic: true, wine: true },
    extraPrefixes: [],
    extraEmuDirs: [],
    extraSteamRoots: [],
    rescanMinutes: 30,
  },
  sources: {
    steam: true,
    exophase: true,
    retroachievements: false,
    raUsername: "",
    raApiKey: "",
    steamApiKey: "",
    language: "english",
    autoFetch: true,
    cacheImages: true,
    requestDelayMs: 1200,
  },
  sharing: {
    profileName: "",
    sharedFolder: null,
    autoExport: true,
    showFriends: true,
  },
};

function isPlainObject(v: unknown): v is Record<string, unknown> {
  return typeof v === "object" && v !== null && !Array.isArray(v);
}

/** Deep-merge `value` over `defaults`: keeps every key of `value`, fills missing ones. */
export function mergeDefaults<T>(defaults: T, value: unknown): T {
  if (!isPlainObject(defaults) || !isPlainObject(value)) {
    return (value === undefined ? structuredClone(defaults) : value) as T;
  }
  const out: Record<string, unknown> = { ...value };
  for (const [k, d] of Object.entries(defaults)) {
    out[k] = k in value ? mergeDefaults(d, value[k]) : structuredClone(d);
  }
  return out as T;
}

export function normalizeSettings(s: unknown): Settings {
  return mergeDefaults(DEFAULT_SETTINGS, s);
}
