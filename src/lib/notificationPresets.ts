import type { NotificationTheme } from "./types";

export type PresetId = NotificationTheme["preset"];

export interface PresetInfo {
  id: PresetId;
  label: string;
  look: Partial<NotificationTheme>;
}

export const PRESETS: PresetInfo[] = [
  {
    id: "xbox360",
    label: "Xbox 360",
    look: {
      background: "#1e1e1e", textColor: "#ffffff", accent: "#7fba00", borderRadius: 48,
      width: 420, height: 96, fontFamily: "system-ui, sans-serif", animation: "slide", position: "bottom-center",
    },
  },
  {
    id: "steam",
    label: "Steam",
    look: {
      background: "#1b2838", textColor: "#c7d5e0", accent: "#66c0f4", borderRadius: 4,
      width: 320, height: 88, fontFamily: "system-ui, sans-serif", animation: "slide", position: "bottom-right",
    },
  },
  {
    id: "ps3",
    label: "PS3",
    look: {
      background: "#0d1117", textColor: "#ffffff", accent: "#8ab4f8", borderRadius: 6,
      width: 380, height: 76, fontFamily: "system-ui, sans-serif", animation: "fade", position: "top-right",
    },
  },
  {
    id: "ps5",
    label: "PS5",
    look: {
      background: "#202024", textColor: "#ffffff", accent: "#0070d1", borderRadius: 14,
      width: 400, height: 88, fontFamily: "system-ui, sans-serif", animation: "fade", position: "top-right",
    },
  },
  {
    id: "minimal",
    label: "Minimal",
    look: {
      background: "#111318", textColor: "#eeeeee", accent: "#e94560", borderRadius: 10,
      width: 340, height: 72, fontFamily: "system-ui, sans-serif", animation: "pop", position: "top-center",
    },
  },
  {
    id: "retro",
    label: "Retro",
    look: {
      background: "#000080", textColor: "#ffffff", accent: "#ffff00", borderRadius: 0,
      width: 420, height: 88, fontFamily: "ui-monospace, monospace", animation: "none", position: "bottom-left",
    },
  },
  { id: "custom", label: "Custom", look: {} },
];

export const FONT_CHOICES = [
  { label: "System UI", value: "system-ui, sans-serif" },
  { label: "Sans serif", value: "\"Segoe UI\", \"Noto Sans\", Helvetica, Arial, sans-serif" },
  { label: "Rounded", value: "\"Nunito\", \"Varela Round\", \"Quicksand\", system-ui, sans-serif" },
  { label: "Condensed", value: "\"Roboto Condensed\", \"Arial Narrow\", system-ui, sans-serif" },
  { label: "Serif", value: "Georgia, \"Noto Serif\", serif" },
  { label: "Monospace", value: "ui-monospace, \"JetBrains Mono\", \"Fira Code\", monospace" },
];

export const TEMPLATE_PLACEHOLDERS = [
  "name", "description", "game", "icon", "points", "rarity", "tier", "progress", "platform",
];

export const DEFAULT_TEMPLATE = `<div style="display:flex;align-items:center;gap:14px;height:100%;padding:0 20px;box-sizing:border-box">
  <img src="{{icon}}" alt="" style="width:56px;height:56px;border-radius:10px;object-fit:cover;flex:none" />
  <div style="min-width:0;overflow:hidden">
    <div style="font-size:11px;opacity:.7;text-transform:uppercase;letter-spacing:.08em">Achievement unlocked · {{tier}}</div>
    <div style="font-size:17px;font-weight:700;white-space:nowrap;overflow:hidden;text-overflow:ellipsis">{{name}}</div>
    <div style="font-size:12px;opacity:.8;white-space:nowrap;overflow:hidden;text-overflow:ellipsis">{{game}} · {{points}}G · {{rarity}} · {{progress}}</div>
  </div>
</div>`;
