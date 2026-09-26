// Typed wrappers for every Tauri command in src-tauri/src/commands.rs, plus event helpers.
import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type * as T from "./types";

export const events = {
  libraryChanged: "library-changed",
  unlock: "unlock",
  activity: "activity",
  nowPlaying: "now-playing",
  settingsChanged: "settings-changed",
  discoveryChanged: "discovery-changed",
  detectorStatus: "detector-status",
  friendsChanged: "friends-changed",
} as const;

export function on<P>(event: string, cb: (payload: P) => void): Promise<UnlistenFn> {
  return listen<P>(event, (e) => cb(e.payload));
}

/** Turn a stored image reference (local absolute path or remote URL) into something <img> can load. */
export function img(ref: string | null | undefined): string | undefined {
  if (!ref) return undefined;
  if (/^(https?:|data:|blob:|asset:)/.test(ref)) return ref;
  return convertFileSrc(ref);
}

export const api = {
  // library
  listGames: () => invoke<T.GameSummary[]>("list_games"),
  getGame: (id: string) => invoke<T.GameDetail>("get_game", { id }),
  createGame: (name: string) => invoke<string>("create_game", { name }),
  updateGame: (id: string, patch: T.GamePatch) => invoke<void>("update_game", { id, patch }),
  deleteGame: (id: string) => invoke<void>("delete_game", { id }),
  suggestLists: (gameId: string) => invoke<T.Suggestion[]>("suggest_lists", { gameId }),
  /** Looks up and caches a cover if the game has none; resolves true when one was found. */
  refreshCover: (gameId: string) => invoke<boolean>("refresh_cover", { gameId }),
  setGameCover: (id: string, pathOrUrl: string) => invoke<void>("set_game_cover", { id, pathOrUrl }),

  // achievements & sets
  setUnlocked: (setId: string, achievementId: string, unlocked: boolean) =>
    invoke<void>("set_unlocked", { setId, achievementId, unlocked }),
  createSet: (gameId: string, name: string, platform: string) =>
    invoke<string>("create_set", { gameId, name, platform }),
  deleteSet: (setId: string) => invoke<void>("delete_set", { setId }),
  setPrimarySet: (setId: string) => invoke<void>("set_primary_set", { setId }),
  saveAchievement: (setId: string, input: T.AchievementInput) =>
    invoke<string>("save_achievement", { setId, input }),
  deleteAchievement: (setId: string, achievementId: string) =>
    invoke<void>("delete_achievement", { setId, achievementId }),
  refreshSet: (setId: string) => invoke<void>("refresh_set", { setId }),

  // sources
  searchLists: (query: string, platform?: string | null) =>
    invoke<T.SearchResult[]>("search_lists", { query, platform: platform ?? null }),
  previewList: (source: string, sourceRef: string) =>
    invoke<T.FetchedSet>("preview_list", { source, sourceRef }),
  /** Returns the game id (new game when gameId is null). */
  attachList: (gameId: string | null, source: string, sourceRef: string) =>
    invoke<string>("attach_list", { gameId, source, sourceRef }),

  // discovery & detection
  listDiscovered: () => invoke<T.DiscoveredGame[]>("list_discovered"),
  scanNow: () => invoke<T.DiscoveredGame[]>("scan_now"),
  acceptDiscovered: (key: string) => invoke<string>("accept_discovered", { key }),
  dismissDiscovered: (key: string, dismissed: boolean) =>
    invoke<void>("dismiss_discovered", { key, dismissed }),
  detectorStatus: () => invoke<T.DetectorStatus[]>("detector_status"),
  nowPlaying: () => invoke<T.NowPlaying[]>("now_playing"),
  getRules: (gameId: string) => invoke<string | null>("get_rules", { gameId }),
  saveRules: (gameId: string, text: string) => invoke<void>("save_rules", { gameId, text }),
  rulesTemplate: (gameId: string) => invoke<string>("rules_template", { gameId }),
  testRules: (gameId: string) => invoke<T.RuleTestResult[]>("test_rules", { gameId }),

  // notifications
  /** kind: "unlock" | "rare" | "ultra_rare" | "completion" | "info" */
  testNotification: (kind: string) => invoke<void>("test_notification", { kind }),

  // settings
  getSettings: () => invoke<T.Settings>("get_settings"),
  saveSettings: (settings: T.Settings) => invoke<void>("save_settings", { settings }),
  resetSettingsSection: (section: keyof T.Settings) =>
    invoke<T.Settings>("reset_settings_section", { section }),
  importSound: (path: string) => invoke<string>("import_sound", { path }),
  /** Copies a local image into the app's cache; returns the cached absolute path. */
  importImage: (path: string) => invoke<string>("import_image", { path }),
  /** Opens an http(s) URL in the browser or an existing local path in its default app. */
  openExternal: (target: string) => invoke<void>("open_external", { target }),

  // collections
  listCollections: () => invoke<T.Collection[]>("list_collections"),
  saveCollection: (collection: T.Collection) => invoke<number>("save_collection", { collection }),
  deleteCollection: (id: number) => invoke<void>("delete_collection", { id }),
  setGameCollection: (gameId: string, collectionId: number, member: boolean) =>
    invoke<void>("set_game_collection", { gameId, collectionId, member }),

  // activity & stats
  recentUnlocks: (limit = 50) => invoke<T.RecentUnlock[]>("recent_unlocks", { limit }),
  activityLog: (limit = 200) => invoke<T.ActivityEntry[]>("activity_log", { limit }),
  getStats: () => invoke<T.Stats>("get_stats"),
  dataPaths: () => invoke<Record<string, string>>("data_paths"),

  // sharing
  myProfile: () => invoke<T.MyProfile>("my_profile"),
  /** Returns the written file path (defaults to the shared folder / profile dir). */
  exportProfile: (path?: string | null) => invoke<string>("export_profile", { path: path ?? null }),
  exportPack: (gameId: string, path: string, includeRules: boolean) =>
    invoke<void>("export_pack", { gameId, path, includeRules }),
  importFile: (path: string) => invoke<T.ImportResult>("import_file", { path }),
  listFriends: () => invoke<T.Friend[]>("list_friends"),
  approveFriend: (publicKey: string, approved: boolean) =>
    invoke<void>("approve_friend", { publicKey, approved }),
  removeFriend: (publicKey: string) => invoke<void>("remove_friend", { publicKey }),
};
