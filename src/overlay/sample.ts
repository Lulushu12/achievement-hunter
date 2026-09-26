// Sample data for previews and test toasts (mirrors src-tauri/src/overlay/sample.rs).
import type { OverlayInfo, RarityTier, UnlockEvent } from "$lib/types";

export type SampleKind = "unlock" | "rare" | "ultra_rare" | "completion";

function icon(from: string, to: string, glyph: string): string {
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">` +
    `<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1">` +
    `<stop offset="0" stop-color="${from}"/><stop offset="1" stop-color="${to}"/></linearGradient></defs>` +
    `<rect width="64" height="64" rx="10" fill="url(#g)"/>` +
    `<text x="32" y="43" font-size="30" text-anchor="middle" font-family="sans-serif" font-weight="700" fill="#fff">${glyph}</text>` +
    `</svg>`;
  return `data:image/svg+xml;utf8,${encodeURIComponent(svg)}`;
}

const SAMPLES: Record<SampleKind, {
  id: string; name: string; description: string; points: number; rarity: number;
  tier: RarityTier; from: string; to: string; glyph: string;
}> = {
  unlock: {
    id: "pole_position", name: "Pole Position", description: "Start a race from the front of the grid.",
    points: 10, rarity: 63.5, tier: "common", from: "#43a047", to: "#1b3d1f", glyph: "1",
  },
  rare: {
    id: "le_mans", name: "Endurance Legend", description: "Win a 24-hour endurance race without pitting for repairs.",
    points: 30, rarity: 7.8, tier: "rare", from: "#1e88e5", to: "#0d2c54", glyph: "★",
  },
  ultra_rare: {
    id: "flawless", name: "Flawless Season", description: "Win every race of a Pro season without using a flashback.",
    points: 100, rarity: 1.2, tier: "ultra_rare", from: "#ffb300", to: "#6d3b00", glyph: "♛",
  },
  completion: {
    id: "world_champion", name: "World Champion", description: "Finish the career mode as season champion.",
    points: 50, rarity: 9.4, tier: "rare", from: "#b0bec5", to: "#37474f", glyph: "♚",
  },
};

export function sampleEvent(kind: SampleKind): UnlockEvent {
  const s = SAMPLES[kind] ?? SAMPLES.unlock;
  const completion = kind === "completion";
  const total = 50;
  return {
    gameId: "sample",
    gameName: "GRID",
    gameCover: null,
    setId: "sample:xbox360",
    setName: "Xbox 360",
    platform: "xbox360",
    achievement: {
      setId: "sample:xbox360",
      id: s.id,
      name: s.name,
      description: s.description,
      icon: icon(s.from, s.to, s.glyph),
      iconLocked: null,
      points: s.points,
      rarityPct: s.rarity,
      hidden: false,
      sortOrder: 0,
      custom: false,
      unlockedAt: new Date().toISOString(),
      unlockSource: "test",
    },
    rarityTier: s.tier,
    unlockedCount: completion ? total : 23,
    totalCount: total,
    isCompletion: completion,
    isTest: true,
  };
}

export function sampleInfo(): OverlayInfo {
  return { title: "Tracking achievements", body: "GRID — 23 / 50 unlocked", icon: null };
}
