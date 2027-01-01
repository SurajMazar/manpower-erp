"use client";
let ctx: AudioContext | null = null;
/** A short two-note chime made in the browser, so no sound file is needed. */
export function playSound(volume: number): void {
  try {
    ctx ??= new AudioContext(); if (ctx.state === "suspended") void ctx.resume();
    const t = ctx.currentTime, v = Math.min(1, Math.max(0, volume / 100)) * 0.25;
    for (const [f, d] of [[660, 0], [880, 0.13]] as const) { const o = ctx.createOscillator(), g = ctx.createGain(); o.frequency.value = f; g.gain.setValueAtTime(0, t + d); g.gain.linearRampToValueAtTime(v, t + d + 0.02); g.gain.exponentialRampToValueAtTime(0.0001, t + d + 0.35); o.connect(g).connect(ctx.destination); o.start(t + d); o.stop(t + d + 0.4); }
  } catch { /* browsers may refuse sound before the first click */ }
}
type Tauri = { core: { invoke: (cmd: string, args?: unknown) => Promise<unknown> } };
export const desktopApp = (): Tauri | null => (typeof window !== "undefined" && "__TAURI__" in window ? (window as unknown as { __TAURI__: Tauri }).__TAURI__ : null);
export function showDesktop(title: string, link: string, open: (to: string) => void): void {
  const t = desktopApp();
  if (t) { void t.core.invoke("notify", { title }).catch(() => null); return; }
  if (typeof Notification === "undefined" || Notification.permission !== "granted") return;
  const n = new Notification(title, { tag: link || title }); n.onclick = () => { window.focus(); if (link) open(link); n.close(); };
}
export async function allowDesktop(): Promise<boolean> { if (desktopApp()) return true; if (typeof Notification === "undefined") return false; return (await Notification.requestPermission()) === "granted"; }
