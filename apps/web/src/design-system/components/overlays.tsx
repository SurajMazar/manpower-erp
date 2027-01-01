"use client";
import { Drawer, Modal } from "antd";
import { useCallback, useRef, type ReactNode } from "react";
import { DirtyCtx } from "./form";
import { confirm } from "./messages";

/** Closing by the cross, the key or a click outside asks first when something was typed. */
function useClose(onClose: () => void) {
  const dirty = useRef(false), tell = useCallback((d: boolean) => { dirty.current = d; }, []);
  return { tell, close: () => { if (!dirty.current) { onClose(); return; } confirm({ title: "Leave without saving?", text: "What you typed will be lost.", action: "Discard changes", danger: true, run: () => { dirty.current = false; onClose(); return Promise.resolve(); } }); } };
}
/** Work on something while the list or record behind it stays in place. */
export function Sheet({ open, onClose, title, children, wide, description, extra, flush, side = "end" }: { open: boolean; onClose: () => void; title: ReactNode; children: ReactNode; wide?: boolean; description?: string; extra?: ReactNode; flush?: boolean; side?: "start" | "end" }) {
  const g = useClose(onClose);
  return <Drawer open={open} onClose={g.close} destroyOnHidden placement={side === "start" ? "left" : "right"} {...(flush ? { styles: { body: { padding: 0 } } } : {})} extra={extra} size={side === "start" ? "min(340px, 92vw)" : wide ? "min(880px, 100vw)" : "min(560px, 100vw)"} title={<div><h2 className="text-lg font-semibold">{title}</h2>{description && <p className="text-sm font-normal text-muted">{description}</p>}</div>} closable={{ placement: "end", "aria-label": "Close" }}><DirtyCtx.Provider value={g.tell}>{children}</DirtyCtx.Provider></Drawer>;
}
/** A short question or a few fields. */
export function Dialog({ open, onClose, title, children, description, wide }: { open: boolean; onClose: () => void; title: string; children?: ReactNode; description?: ReactNode; wide?: boolean }) {
  const g = useClose(onClose);
  return <Modal open={open} onCancel={g.close} footer={null} destroyOnHidden title={title} width={wide ? 720 : 460} closable={{ "aria-label": "Close" }}><DirtyCtx.Provider value={g.tell}>{description && <div className="mb-4 text-muted">{description}</div>}{children}</DirtyCtx.Provider></Modal>;
}
