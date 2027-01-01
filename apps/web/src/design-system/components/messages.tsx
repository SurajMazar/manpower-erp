"use client";
import { App, Modal } from "antd";
import { useEffect, useState, type ReactNode } from "react";
import { create } from "zustand";
import { ApiError } from "@/lib/api";
import { Button } from "./actions";
import { Field, Form, Textarea } from "./form";
import { Note, type Tone } from "./status";

// ---- short messages: one system, Ant Design's ----
type Say = (text: string, tone: Tone) => void;
let say: Say | null = null; const early: [string, Tone][] = [];
export const toast = (text: string, tone: Tone = "ok") => { if (say) say(text, tone); else early.push([text, tone]); };

// ---- asking before acting ----
type Confirm = { title: string; text?: ReactNode; action: string; danger?: boolean; reason?: boolean | "optional"; run: (reason: string) => Promise<unknown> };
const useConfirm = create<{ now: Confirm | null; set: (c: Confirm | null) => void }>((set) => ({ now: null, set: (now) => set({ now }) }));
export const confirm = (c: Confirm) => useConfirm.getState().set(c);

export function Messenger() {
  const { message } = App.useApp(), { now, set } = useConfirm();
  useEffect(() => {
    say = (content, tone) => void message.open({ type: tone === "danger" ? "error" : tone === "warn" ? "warning" : tone === "ok" ? "success" : "info", content: <span role={tone === "danger" ? "alert" : "status"}>{content}</span>, duration: tone === "danger" ? 9 : 4 });
    for (const [t, k] of early.splice(0)) say(t, k);
    return () => { say = null; };
  }, [message]);
  return now ? <Ask key={now.title} c={now} close={() => set(null)} /> : null;
}
function Ask({ c, close }: { c: Confirm; close: () => void }) {
  const [reason, setReason] = useState(""), [busy, setBusy] = useState(false), [error, setError] = useState("");
  const go = async () => {
    if (c.reason === true && !reason.trim()) { setError("Give a reason"); return; }
    setBusy(true); setError("");
    try { await c.run(reason.trim()); close(); } catch (x) { setError(x instanceof ApiError ? (Object.values(x.fields)[0] ?? x.message) : "This did not work. Try again"); setBusy(false); }
  };
  return <Modal open onCancel={close} title={c.title} footer={null} width={440} zIndex={1300}><Form onSubmit={() => void go()} className="grid gap-4">{c.text && <div className="text-muted">{c.text}</div>}{c.reason && <Field label="Reason" required={c.reason === true} error={error}><Textarea rows={3} value={reason} onChange={(e) => setReason(e.target.value)} autoFocus /></Field>}{error && !c.reason && <Note tone="danger">{error}</Note>}<div className="flex flex-wrap justify-end gap-2"><Button onClick={close}>Cancel</Button><Button type="submit" look={c.danger ? "danger" : "primary"} busy={busy}>{c.action}</Button></div></Form></Modal>;
}
