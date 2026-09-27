// Mirrors src-tauri/src/models.rs and src-tauri/src/settings.rs — keep in sync.

export interface Game {
  id: string;
  name: string;
  sortName: string | null;
  cover: string | null;
  steamAppid: number | null;
  exeNames: string[];
  runner: string | null;
  installPath: string | null;
  prefixPath: string | null;
  favorite: boolean;
  hidden: boolean;
  notes: string;
  addedAt: string;
  lastPlayedAt: string | null;
  playtimeSec: number;
}

/** Only set fields are changed. For nullable fields, pass `null` to clear. */
export interface GamePatch {
  name?: string;
  sortName?: string;
  cover?: string;
  steamAppid?: number | null;
  exeNames?: string[];
  runner?: string | null;
  installPath?: string | null;
  prefixPath?: string | null;
  favorite?: boolean;
  hidden?: boolean;
  notes?: string;
}

export interface GameSummary {
  id: string;
  name: string;
  sortName: string | null;
  cover: string | null;
  runner: string | null;
  platforms: string[];
  total: number;
  unlocked: number;
  pointsTotal: number;
  pointsUnlocked: number;
  lastUnlockAt: string | null;
  lastPlayedAt: string | null;
  playtimeSec: number;
  favorite: boolean;
  hidden: boolean;
  collections: number[];
  addedAt: string;
}

export interface AchievementSet {
  /** Always `${gameId}:${setKey}` */
  id: string;
  gameId: string;
  setKey: string;
  name: string;
  platform: string;
  source: string;
  sourceRef: string | null;
  fetchedAt: string | null;
  isPrimary: boolean;
}

export interface Achievement {
  setId: string;
  id: string;
  name: string;
  description: string;
  /** Local absolute path (use `img()` from api.ts) or remote URL. */
  icon: string | null;
  iconLocked: string | null;
  points: number | null;
  rarityPct: number | null;
  hidden: boolean;
  sortOrder: number;
  custom: boolean;
  unlockedAt: string | null;
  unlockSource: string | null;
}

export interface SetDetail {
  set: AchievementSet;
  achievements: Achievement[];
}

export interface FriendProgress {
  publicKey: string;
  name: string;
  setId: string;
  /** [achievementId, unlockedAt] */
  unlocked: [string, string][];
}

export interface GameDetail {
  game: Game;
  sets: SetDetail[];
  collections: number[];
  friends: FriendProgress[];
}

export interface AchievementInput {
  id?: string | null;
  name: string;
  description: string;
  icon?: string | null;
  iconLocked?: string | null;
  points?: number | null;
  rarityPct?: number | null;
  hidden: boolean;
}

export interface FetchedAchievement {
  id: string;
  name: string;
  description: string;
  iconUrl: string | null;
  iconLockedUrl: string | null;
  points: number | null;
  rarityPct: number | null;
  hidden: boolean;
}

export interface FetchedSet {
  platform: string;
  source: string;
  sourceRef: string;
  name: string;
  gameName: string;
  coverUrl: string | null;
  achievements: FetchedAchievement[];
}

export interface SearchResult {
  source: string;
  sourceRef: string;
  title: string;
  platform: string;
  achievementCount: number | null;
  url: string | null;
  coverUrl: string | null;
}

export interface Suggestion {
  result: SearchResult;
  /** 0..1 — 1.0 means an unambiguous exact match */
  confidence: number;
  reason: string;
}

export interface DiscoveredGame {
  key: string;
  runner: string;
  externalId: string;
  name: string;
  steamAppid: number | null;
  exeNames: string[];
  installPath: string | null;
  prefixPath: string | null;
  gameId: string | null;
  dismissed: boolean;
  hasLocalAchievements: boolean;
}

export interface DetectorStatus {
  kind: string;
  label: string;
  enabled: boolean;
  state: "ok" | "idle" | "error" | "disabled";
  detail: string;
  watchedPaths: string[];
  lastEventAt: string | null;
}

export interface NowPlaying {
  gameId: string;
  gameName: string;
  startedAt: string;
  pid: number;
}

export interface RuleTestResult {
  achievementId: string;
  matched: boolean;
  detail: string;
}

export type RarityTier = "common" | "uncommon" | "rare" | "ultra_rare" | "unknown";

export interface UnlockEvent {
  gameId: string;
  gameName: string;
  gameCover: string | null;
  setId: string;
  setName: string;
  platform: string;
  achievement: Achievement;
  rarityTier: RarityTier;
  unlockedCount: number;
  totalCount: number;
  isCompletion: boolean;
  isTest: boolean;
}

export interface OverlayInfo {
  title: string;
  body: string;
  icon: string | null;
}

export interface Collection {
  /** 0 when creating */
  id: number;
  name: string;
  color: string;
  icon: string | null;
  sortOrder: number;
}

export interface RecentUnlock {
  gameId: string;
  gameName: string;
  setId: string;
  achievement: Achievement;
}

export interface ActivityEntry {
  id: number;
  ts: string;
  level: "info" | "warn" | "error";
  area: string;
  message: string;
}

export interface Stats {
  games: number;
  achievements: number;
  unlocked: number;
  points: number;
  completedGames: number;
  rarest: RecentUnlock | null;
  /** [YYYY-MM-DD, count] for the last 365 days */
  perDay: [string, number][];
}

export interface MyProfile {
  name: string;
  publicKey: string;
  fingerprint: string;
}

export interface Friend {
  publicKey: string;
  fingerprint: string;
  name: string;
  approved: boolean;
  lastSeen: string | null;
  games: number;
  unlocked: number;
}

export interface ImportResult {
  kind: "pack" | "profile" | "rules";
  gamesAdded: number;
  setsAdded: number;
  achievementsAdded: number;
  friend: Friend | null;
  messages: string[];
}

// ------------------------------------------------------------------ settings

export interface TierStyle {
  accent: string;
  glow: boolean;
  sound: string | null;
  label: string;
}

export type ToastPosition =
  | "top-left" | "top-center" | "top-right"
  | "bottom-left" | "bottom-center" | "bottom-right";

export interface NotificationTheme {
  enabled: boolean;
  preset: "xbox360" | "steam" | "ps3" | "ps5" | "minimal" | "retro" | "custom";
  position: ToastPosition;
  offsetX: number;
  offsetY: number;
  monitor: string | null;
  durationMs: number;
  width: number;
  height: number;
  scale: number;
  animation: "slide" | "fade" | "pop" | "none";
  background: string;
  textColor: string;
  accent: string;
  fontFamily: string;
  borderRadius: number;
  opacity: number;
  showIcon: boolean;
  showGameName: boolean;
  showDescription: boolean;
  showPoints: boolean;
  showRarity: boolean;
  showProgress: boolean;
  soundEnabled: boolean;
  volume: number;
  soundFile: string | null;
  tierUncommonBelow: number;
  tierRareBelow: number;
  tierUltraRareBelow: number;
  /** keys: common | uncommon | rare | ultra_rare | completion */
  tierStyles: Record<string, TierStyle>;
  completionToast: boolean;
  playingToast: boolean;
  queueGapMs: number;
  customCss: string;
  /** Placeholders: {{name}} {{description}} {{game}} {{icon}} {{points}} {{rarity}} {{tier}} {{progress}} {{platform}} */
  customTemplate: string | null;
}

export interface Settings {
  general: {
    autostart: boolean;
    startMinimized: boolean;
    closeToTray: boolean;
    backfillNotifications: boolean;
    autoAddWithAchievements: boolean;
  };
  ui: {
    theme: "dark" | "light" | "system";
    accent: string;
    density: "comfortable" | "compact";
    libraryView: "grid" | "list";
    librarySort: "name" | "recent" | "progress" | "playtime" | "added";
    librarySortDesc: boolean;
    libraryFilter: "all" | "in_progress" | "completed" | "not_started" | "favorites";
    showHiddenGames: boolean;
    cardSize: number;
    achievementSort: "default" | "locked_last" | "unlocked_first" | "rarity" | "points" | "name" | "unlock_date";
    revealHidden: boolean;
    lockedStyle: "dim" | "hide" | "show";
    showRarity: boolean;
    showPoints: boolean;
    fontScale: number;
    customCss: string;
  };
  notification: NotificationTheme;
  detection: {
    steamClient: boolean;
    steamEmu: boolean;
    eaEmu: boolean;
    xenia: boolean;
    rules: boolean;
    processWatch: boolean;
    processPollSecs: number;
    runners: Record<string, boolean>;
    extraPrefixes: string[];
    extraEmuDirs: string[];
    extraSteamRoots: string[];
    rescanMinutes: number;
  };
  sources: {
    steam: boolean;
    exophase: boolean;
    retroachievements: boolean;
    raUsername: string;
    raApiKey: string;
    steamApiKey: string;
    language: string;
    autoFetch: boolean;
    cacheImages: boolean;
    requestDelayMs: number;
  };
  sharing: {
    profileName: string;
    sharedFolder: string | null;
    autoExport: boolean;
    showFriends: boolean;
  };
}
