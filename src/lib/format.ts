import type { NotificationTheme, RarityTier } from "./types";

export function errMsg(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  if (e && typeof e === "object" && "message" in e) return String((e as { message: unknown }).message);
  try {
    return JSON.stringify(e);
  } catch {
    return String(e);
  }
}

function toDate(iso: string | null | undefined): Date | null {
  if (!iso) return null;
  const d = new Date(iso);
  return isNaN(d.getTime()) ? null : d;
}

export function fmtDate(iso: string | null | undefined): string {
  const d = toDate(iso);
  return d ? d.toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" }) : "—";
}

export function fmtDateTime(iso: string | null | undefined): string {
  const d = toDate(iso);
  return d
    ? d.toLocaleString(undefined, { year: "numeric", month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" })
    : "—";
}

export function fmtTime(iso: string | null | undefined): string {
  const d = toDate(iso);
  return d ? d.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" }) : "";
}

export function relTime(iso: string | null | undefined): string {
  const d = toDate(iso);
  if (!d) return "never";
  const s = Math.round((Date.now() - d.getTime()) / 1000);
  if (s < 45) return "just now";
  const m = Math.round(s / 60);
  if (m < 60) return `${m} min ago`;
  const h = Math.round(m / 60);
  if (h < 24) return `${h} h ago`;
  const days = Math.round(h / 24);
  if (days === 1) return "yesterday";
  if (days < 30) return `${days} days ago`;
  return fmtDate(iso);
}

export function fmtPlaytime(sec: number | null | undefined): string {
  if (!sec || sec < 60) return sec ? "<1m" : "—";
  const h = Math.floor(sec / 3600);
  const m = Math.floor((sec % 3600) / 60);
  if (h === 0) return `${m}m`;
  return m ? `${h}h ${m}m` : `${h}h`;
}

export function pct(unlocked: number, total: number): number {
  return total > 0 ? Math.round((unlocked / total) * 100) : 0;
}

export function fmtPct(p: number | null | undefined): string {
  if (p == null) return "—";
  if (p < 0.1) return "<0.1%";
  return p < 10 ? `${p.toFixed(1)}%` : `${Math.round(p)}%`;
}

export function initials(name: string): string {
  const words = name
    .replace(/[^\p{L}\p{N}\s]/gu, " ")
    .split(/\s+/)
    .filter(Boolean);
  if (words.length === 0) return "?";
  if (words.length === 1) return words[0].slice(0, 2).toUpperCase();
  return (words[0][0] + words[1][0]).toUpperCase();
}

export function hashHue(s: string): number {
  let h = 0;
  for (let i = 0; i < s.length; i++) h = (h * 31 + s.charCodeAt(i)) | 0;
  return Math.abs(h) % 360;
}

export function placeholderGradient(name: string): string {
  const h = hashHue(name);
  return `linear-gradient(145deg, hsl(${h} 55% 32%), hsl(${(h + 40) % 360} 60% 16%))`;
}

export interface PlatformInfo {
  id: string;
  label: string;
  short: string;
  color: string;
}

export const PLATFORMS: PlatformInfo[] = [
  { id: "steam", label: "Steam", short: "Steam", color: "#66c0f4" },
  { id: "xbox360", label: "Xbox 360", short: "X360", color: "#7fba00" },
  { id: "xboxone", label: "Xbox One/Series", short: "XB1", color: "#107c10" },
  { id: "gfwl", label: "GFWL", short: "GFWL", color: "#9bc848" },
  { id: "ps3", label: "PS3", short: "PS3", color: "#8a9bb5" },
  { id: "ps4", label: "PS4", short: "PS4", color: "#2f6fd6" },
  { id: "ps5", label: "PS5", short: "PS5", color: "#e8e8e8" },
  { id: "psvita", label: "Vita", short: "Vita", color: "#4a90e2" },
  { id: "retro", label: "Retro", short: "Retro", color: "#e0a030" },
];

export function platformInfo(id: string): PlatformInfo {
  return (
    PLATFORMS.find((p) => p.id === id) ?? {
      id,
      label: id === "custom" ? "Custom" : capitalize(id),
      short: id === "custom" ? "Custom" : capitalize(id).slice(0, 6),
      color: "#9aa0ad",
    }
  );
}

const SOURCE_LABELS: Record<string, string> = {
  steam_community: "Steam Community",
  steam_local: "Local Steam cache",
  exophase: "Exophase",
  retroachievements: "RetroAchievements",
  pack: "Achievement pack",
  user: "Custom",
};

export function sourceLabel(id: string): string {
  return SOURCE_LABELS[id] ?? capitalize(id.replace(/_/g, " "));
}

const UNLOCK_SOURCE_LABELS: Record<string, string> = {
  manual: "Manual",
  steam_client: "Steam",
  steam_emu: "Emulator",
  rule: "Rule",
  import: "Import",
};

export function unlockSourceLabel(id: string | null): string {
  if (!id) return "";
  return UNLOCK_SOURCE_LABELS[id] ?? capitalize(id.replace(/_/g, " "));
}

const RUNNER_LABELS: Record<string, string> = {
  steam: "Steam",
  lutris: "Lutris",
  heroic: "Heroic",
  wine: "Wine",
  native: "Native",
  emu: "Emulator saves",
  emulator: "Emulator saves",
  steam_emu: "Emulator saves",
};

export function runnerLabel(id: string | null | undefined): string {
  if (!id) return "";
  return RUNNER_LABELS[id] ?? capitalize(id.replace(/_/g, " "));
}

export function capitalize(s: string): string {
  return s ? s[0].toUpperCase() + s.slice(1) : s;
}

export function tierFor(rarity: number | null | undefined, t: NotificationTheme): RarityTier {
  if (rarity == null) return "unknown";
  if (rarity < t.tierUltraRareBelow) return "ultra_rare";
  if (rarity < t.tierRareBelow) return "rare";
  if (rarity < t.tierUncommonBelow) return "uncommon";
  return "common";
}

export function tierColor(tier: RarityTier, t: NotificationTheme): string {
  return t.tierStyles[tier]?.accent ?? "var(--text-faint)";
}

export function tierLabel(tier: RarityTier, t: NotificationTheme): string {
  if (tier === "unknown") return "Unknown";
  return t.tierStyles[tier]?.label || capitalize(tier.replace("_", " "));
}

export function dayKey(iso: string): string {
  const d = new Date(iso);
  if (isNaN(d.getTime())) return iso.slice(0, 10);
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

export function dayLabel(key: string): string {
  const today = dayKey(new Date().toISOString());
  const y = new Date(Date.now() - 86400000);
  if (key === today) return "Today";
  if (key === dayKey(y.toISOString())) return "Yesterday";
  const [yy, mm, dd] = key.split("-").map(Number);
  return new Date(yy, mm - 1, dd).toLocaleDateString(undefined, {
    weekday: "long",
    month: "long",
    day: "numeric",
    year: yy === new Date().getFullYear() ? undefined : "numeric",
  });
}

export function debounce<A extends unknown[]>(fn: (...a: A) => void, ms: number): (...a: A) => void {
  let t: ReturnType<typeof setTimeout> | undefined;
  return (...a: A) => {
    clearTimeout(t);
    t = setTimeout(() => fn(...a), ms);
  };
}

export function isTypingTarget(el: EventTarget | null): boolean {
  if (!(el instanceof HTMLElement)) return false;
  return el.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(el.tagName);
}

export async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}
