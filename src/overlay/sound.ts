// Toast sounds: built-in chimes synthesized with WebAudio (no audio files), or a user file.
import { img } from "$lib/api";
import type { NotificationTheme } from "$lib/types";

let ctx: AudioContext | null = null;
const buffers = new Map<string, Promise<AudioBuffer>>();

function audio(): AudioContext {
  if (!ctx) ctx = new AudioContext();
  return ctx;
}

const hz = (midi: number) => 440 * Math.pow(2, (midi - 69) / 12);

interface Voice {
  /** MIDI note */
  n: number;
  /** start offset (s) */
  t: number;
  /** decay length (s) */
  d: number;
  type?: OscillatorType;
  gain?: number;
  attack?: number;
  /** extra partials as [ratio, relative gain] — cheap bell/mallet timbre */
  partials?: [number, number][];
}

interface Recipe {
  voices: Voice[];
  /** feedback-delay tail for the richer variants */
  echo?: boolean;
}

const BELL: [number, number][] = [[2, 0.35], [3.01, 0.12], [4.2, 0.06]];
const SOFT: [number, number][] = [[2, 0.2]];

function arp(notes: number[], step: number, base: Omit<Voice, "n" | "t">): Voice[] {
  return notes.map((n, i) => ({ ...base, n, t: i * step }));
}

function recipe(preset: string, tier: string): Recipe {
  const rich = tier === "rare" || tier === "ultra_rare" || tier === "completion";
  const ultra = tier === "ultra_rare" || tier === "completion";
  switch (preset) {
    case "steam":
      return rich
        ? { echo: true, voices: arp(ultra ? [81, 85, 88, 93, 97] : [81, 85, 88, 93], 0.075, { d: 0.9, type: "triangle", gain: 0.5, partials: SOFT }) }
        : { voices: arp([81, 88], 0.085, { d: 0.55, type: "triangle", gain: 0.5, partials: SOFT }) };
    case "ps3":
      return rich
        ? { echo: true, voices: [...arp([91, 96, 103], 0.06, { d: 1.1, gain: 0.35, partials: BELL }), ...(ultra ? [{ n: 108, t: 0.2, d: 1.4, gain: 0.2, partials: BELL }] : [])] }
        : { voices: [{ n: 96, t: 0, d: 0.8, gain: 0.4, partials: BELL }] };
    case "ps5":
      return rich
        ? { echo: true, voices: arp(ultra ? [72, 76, 79, 84, 88, 91] : [72, 76, 79, 84, 88], 0.05, { d: 1.6, gain: 0.22, attack: 0.03, partials: SOFT }) }
        : { voices: arp([76, 79, 84], 0.045, { d: 1.1, gain: 0.22, attack: 0.03, partials: SOFT }) };
    case "retro":
      return rich
        ? { voices: arp(ultra ? [72, 76, 79, 84, 88, 91, 96] : [72, 76, 79, 84, 88], 0.055, { d: 0.12, type: "square", gain: 0.12 }).concat([{ n: ultra ? 96 : 88, t: ultra ? 0.39 : 0.28, d: 0.35, type: "square", gain: 0.12 }]) }
        : { voices: [{ n: 83, t: 0, d: 0.07, type: "square", gain: 0.12 }, { n: 88, t: 0.07, d: 0.3, type: "square", gain: 0.12 }] };
    case "minimal":
      return rich
        ? { echo: true, voices: arp([84, 91], 0.09, { d: 0.6, gain: 0.35 }) }
        : { voices: [{ n: 84, t: 0, d: 0.35, gain: 0.35 }] };
    default: // xbox360 and custom
      return rich
        ? { echo: true, voices: arp(ultra ? [76, 83, 88, 95, 100] : [76, 83, 88, 95], 0.07, { d: 1.0, gain: 0.35, partials: BELL }) }
        : { voices: arp([76, 83], 0.09, { d: 0.7, gain: 0.4, partials: BELL }) };
  }
}

function playRecipe(ac: AudioContext, r: Recipe, volume: number): void {
  const t0 = ac.currentTime + 0.02;
  const master = ac.createGain();
  master.gain.value = volume;
  // Overlapping arpeggio voices can sum above 1.0; limit instead of clipping.
  const limiter = ac.createDynamicsCompressor();
  limiter.threshold.value = -6;
  limiter.ratio.value = 12;
  master.connect(limiter).connect(ac.destination);

  let bus: AudioNode = master;
  if (r.echo) {
    const dry = ac.createGain();
    const delay = ac.createDelay(1);
    const fb = ac.createGain();
    const tone = ac.createBiquadFilter();
    delay.delayTime.value = 0.16;
    fb.gain.value = 0.28;
    tone.type = "lowpass";
    tone.frequency.value = 3500;
    dry.connect(master);
    dry.connect(delay);
    delay.connect(tone);
    tone.connect(fb);
    fb.connect(delay);
    tone.connect(master);
    bus = dry;
  }

  let end = 0;
  for (const v of r.voices) {
    const start = t0 + v.t;
    const attack = v.attack ?? 0.005;
    const peak = v.gain ?? 0.3;
    const env = ac.createGain();
    env.gain.setValueAtTime(0.0001, start);
    env.gain.exponentialRampToValueAtTime(peak, start + attack);
    env.gain.exponentialRampToValueAtTime(0.0001, start + attack + v.d);
    env.connect(bus);
    const parts: [number, number][] = [[1, 1], ...(v.partials ?? [])];
    for (const [ratio, g] of parts) {
      const osc = ac.createOscillator();
      osc.type = ratio === 1 ? (v.type ?? "sine") : "sine";
      osc.frequency.value = hz(v.n) * ratio;
      let node: AudioNode = osc;
      if (g !== 1) {
        const pg = ac.createGain();
        pg.gain.value = g;
        osc.connect(pg);
        node = pg;
      }
      node.connect(env);
      osc.start(start);
      osc.stop(start + attack + v.d + 0.05);
    }
    end = Math.max(end, v.t + attack + v.d);
  }
  window.setTimeout(() => limiter.disconnect(), (end + 2) * 1000);
}

function loadBuffer(ac: AudioContext, url: string): Promise<AudioBuffer> {
  let p = buffers.get(url);
  if (!p) {
    p = fetch(url)
      .then((r) => {
        if (!r.ok) throw new Error(`HTTP ${r.status}`);
        return r.arrayBuffer();
      })
      .then((b) => ac.decodeAudioData(b));
    p.catch(() => buffers.delete(url));
    buffers.set(url, p);
  }
  return p;
}

async function playFile(ac: AudioContext, path: string, volume: number): Promise<void> {
  const url = img(path);
  if (!url) throw new Error("no sound file");
  try {
    const buf = await loadBuffer(ac, url);
    const src = ac.createBufferSource();
    const g = ac.createGain();
    g.gain.value = volume;
    src.buffer = buf;
    src.connect(g).connect(ac.destination);
    src.start();
  } catch {
    // Some formats/protocols only work through the media element pipeline.
    const el = new Audio(url);
    el.volume = volume;
    await el.play();
  }
}

/** tier: "common" | "uncommon" | "rare" | "ultra_rare" | "completion" | "info" */
export async function playSound(theme: NotificationTheme, tier: string): Promise<void> {
  if (!theme.soundEnabled) return;
  const volume = Math.min(1, Math.max(0, Number.isFinite(theme.volume) ? theme.volume : 0.6));
  if (volume <= 0) return;
  const ac = audio();
  if (ac.state === "suspended") {
    try { await ac.resume(); } catch { /* autoplay policy; the next attempt may succeed */ }
  }
  const file = theme.tierStyles?.[tier]?.sound || theme.soundFile;
  if (file) {
    try {
      await playFile(ac, file, volume);
      return;
    } catch {
      // fall back to the built-in chime
    }
  }
  if (tier === "info") {
    const first = recipe(theme.preset, "common").voices[0];
    playRecipe(ac, { voices: [{ ...first, d: Math.min(first.d, 0.3), gain: (first.gain ?? 0.3) * 0.6 }] }, volume);
    return;
  }
  playRecipe(ac, recipe(theme.preset, tier), volume);
}
