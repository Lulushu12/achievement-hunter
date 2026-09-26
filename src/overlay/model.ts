// Turns an UnlockEvent / OverlayInfo + theme into the flat data every preset renders.
import { img } from "$lib/api";
import type { NotificationTheme, OverlayInfo, UnlockEvent } from "$lib/types";

export type ToastKind = "unlock" | "completion" | "info";
export type Trophy = "bronze" | "silver" | "gold" | "platinum";

export interface ToastModel {
  kind: ToastKind;
  /** Key into theme.tierStyles and the sound tier: common | uncommon | rare | ultra_rare | completion | info */
  tier: string;
  tierLabel: string;
  /** Accent for this toast: tier accent for rare+ / completion, else theme.accent. */
  accent: string;
  tierAccent: string;
  glow: boolean;
  /** rare, ultra_rare or completion — presets add extra flourish. */
  special: boolean;
  name: string;
  description: string;
  game: string;
  icon: string | undefined;
  points: number | null;
  rarityPct: number | null;
  rarityText: string;
  unlocked: number;
  total: number;
  progressPct: number;
  progressText: string;
  platform: string;
  trophy: Trophy;
}

export const TROPHY_COLORS: Record<Trophy, string> = {
  bronze: "#c47a3a",
  silver: "#c9ced6",
  gold: "#f2c230",
  platinum: "#dfe8f0",
};

const DEFAULT_LABELS: Record<string, string> = {
  common: "Common",
  uncommon: "Uncommon",
  rare: "Rare",
  ultra_rare: "Ultra rare",
  completion: "Completed",
  info: "",
};

export function formatRarity(pct: number | null): string {
  if (pct == null || !Number.isFinite(pct)) return "";
  const v = pct < 1 ? pct.toFixed(2) : pct < 10 ? pct.toFixed(1) : Math.round(pct).toString();
  return `${v}%`;
}

function trophyFor(tier: string): Trophy {
  switch (tier) {
    case "completion": return "platinum";
    case "ultra_rare":
    case "rare": return "gold";
    case "uncommon": return "silver";
    default: return "bronze";
  }
}

export function buildModel(
  theme: NotificationTheme,
  event: UnlockEvent | undefined,
  info: OverlayInfo | undefined,
  completion: boolean | undefined,
): ToastModel {
  const isCompletion = !!event && event.isCompletion && completion !== false;
  const kind: ToastKind = !event ? "info" : isCompletion ? "completion" : "unlock";
  const tier =
    kind === "info" ? "info"
    : kind === "completion" ? "completion"
    : event!.rarityTier === "unknown" ? "common" : event!.rarityTier;
  const style = theme.tierStyles?.[tier];
  const tierAccent = style?.accent || theme.accent;
  const special = tier === "rare" || tier === "ultra_rare" || tier === "completion";
  const accent = special ? tierAccent : theme.accent;
  const unlocked = event?.unlockedCount ?? 0;
  const total = event?.totalCount ?? 0;
  const progressPct = total > 0 ? Math.min(100, Math.max(0, (unlocked / total) * 100)) : 0;

  const base = {
    kind, tier, special, tierAccent, accent,
    tierLabel: style?.label || DEFAULT_LABELS[tier] || tier,
    glow: !!style?.glow,
    unlocked, total, progressPct,
    progressText: total > 0 ? `${unlocked}/${total}` : "",
    platform: event?.platform ?? "",
    trophy: trophyFor(tier),
  };

  if (!event) {
    return {
      ...base,
      name: info?.title ?? "",
      description: info?.body ?? "",
      game: "",
      icon: img(info?.icon),
      points: null,
      rarityPct: null,
      rarityText: "",
    };
  }

  if (kind === "completion") {
    return {
      ...base,
      name: event.gameName,
      description: `All ${total} achievements unlocked`,
      game: event.gameName,
      icon: img(event.gameCover) ?? img(event.achievement.icon),
      points: null,
      rarityPct: null,
      rarityText: "",
    };
  }

  const a = event.achievement;
  return {
    ...base,
    name: a.name,
    description: a.description,
    game: event.gameName,
    icon: img(a.icon),
    points: a.points,
    rarityPct: a.rarityPct,
    rarityText: formatRarity(a.rarityPct),
  };
}

const ESC: Record<string, string> = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;", "`": "&#96;" };

export function escapeHtml(s: string): string {
  return s.replace(/[&<>"'`]/g, (c) => ESC[c]);
}

/** Only allow URL schemes an <img> can load locally; anything else becomes empty. */
function safeUrl(u: string | undefined): string {
  if (!u) return "";
  return /^(data:image\/|asset:|https?:|blob:)/i.test(u) ? u : "";
}

export function renderTemplate(template: string, m: ToastModel): string {
  const values: Record<string, string> = {
    name: m.name,
    description: m.description,
    game: m.game,
    icon: safeUrl(m.icon),
    points: m.points == null ? "" : String(m.points),
    rarity: m.rarityText,
    tier: m.tierLabel,
    progress: m.progressText,
    platform: m.platform,
  };
  return template.replace(/\{\{\s*(\w+)\s*\}\}/g, (whole, key: string) =>
    key in values ? escapeHtml(values[key]) : whole,
  );
}
