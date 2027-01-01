"use client";
/**
 * Reads the daily summary with the open Kokoro model, entirely in the browser.
 * The engine is served from this app (scripts/voice-engine.mjs). The voice itself comes from Hugging Face and is kept by the browser.
 * The text comes from /notifications/digest, which holds counts only: no names, numbers of passports or codes.
 */
type Model = { generate: (t: string, o: { voice: string }) => Promise<{ toBlob: () => Blob }> };
let model: Promise<Model> | null = null;
export async function speak(text: string, volume: number, status: (s: string) => void): Promise<void> {
  status("Loading the voice…");
  model ??= import("kokoro-js").then((m) => { m.env.wasmPaths = "/voice/"; return m.KokoroTTS.from_pretrained("onnx-community/Kokoro-82M-v1.0-ONNX", { dtype: "q8", device: "wasm", progress_callback: (p: { status: string; progress?: number }) => { if (p.status === "progress" && p.progress) status(`Loading the voice, ${Math.round(p.progress)}%`); } }) as unknown as Promise<Model>; }).catch((e: unknown) => { model = null; throw e; });
  const m = await model; status("Preparing the speech…");
  const sound = await m.generate(text, { voice: "af_heart" }); status("Speaking…");
  const url = URL.createObjectURL(sound.toBlob()), a = new Audio(url); a.volume = Math.min(1, volume / 100);
  await new Promise<void>((ok, no) => { a.onended = () => ok(); a.onerror = () => no(new Error("audio")); void a.play().catch(no); }).finally(() => URL.revokeObjectURL(url));
}
