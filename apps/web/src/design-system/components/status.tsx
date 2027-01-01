"use client";
import { Alert, Tag } from "antd";
import type { ReactNode } from "react";
import { cn } from "../utils/cn";

export type Tone = "ok" | "warn" | "danger" | "info" | "muted";
const INK: Record<Tone, string> = { ok: "text-ok", warn: "text-warn", danger: "text-danger", info: "text-info", muted: "text-muted" };
const DOT: Record<Tone, string> = { ok: "bg-ok", warn: "bg-warn", danger: "bg-danger", info: "bg-info", muted: "bg-line-strong" };
/** A state in words with a mark. The mark is hollow while something is still expected, so it does not depend on colour. */
export const Status = ({ tone = "muted", children, className }: { tone?: Tone; children: ReactNode; className?: string }) => <span className={cn("inline-flex items-center gap-1.5 whitespace-nowrap", className)}><span aria-hidden className={cn("size-2 shrink-0", tone === "warn" ? "rounded-full border-2 border-warn" : tone === "danger" ? "rotate-45 bg-danger" : cn("rounded-full", DOT[tone]))} /><span className={tone === "danger" ? "font-medium text-danger" : ""}>{children}</span></span>;
const TAG = { ok: "success", warn: "warning", danger: "error", info: "processing", muted: "default" } as const;
export const Badge = ({ tone = "muted", children, className }: { tone?: Tone; children: ReactNode; className?: string }) => <Tag variant="filled" color={TAG[tone]} className={cn("me-0", INK[tone], className)}>{children}</Tag>;
const ALERT = { ok: "success", warn: "warning", danger: "error", info: "info", muted: "info" } as const;
export const Note = ({ tone = "info", children, className, action }: { tone?: Tone; children: ReactNode; className?: string; action?: ReactNode }) => <Alert type={ALERT[tone]} showIcon title={<div className="[overflow-wrap:anywhere]">{children}</div>} action={action} role={tone === "danger" ? "alert" : "note"} {...(className ? { className } : {})} />;

/** A rubber stamp for decisions on papers: verified, posted, approved. Never on ordinary records. */
export const Stamp = ({ children, tone = "ok", sub }: { children: ReactNode; tone?: Tone; sub?: ReactNode }) => <span className={cn("stamp", INK[tone])}><span>{children}</span>{sub && <small>{sub}</small>}</span>;
