"use client";
import { Empty as AntEmpty, Result, Skeleton as AntSkeleton } from "antd";
import type { ReactNode } from "react";
import { ApiError } from "@/lib/api";
import { Lock, RefreshCw, Search, AlertTriangle } from "../icons";
import { Button } from "./actions";

export const Skeleton = ({ rows = 6 }: { rows?: number }) => <div role="status" aria-label="Loading" className="py-3"><AntSkeleton active title={false} paragraph={{ rows, width: Array.from({ length: rows }, (_, i) => `${96 - ((i * 17) % 38)}%`) }} /></div>;
export const Empty = ({ title, children, action }: { title: string; children?: ReactNode; action?: ReactNode }) => <AntEmpty className="my-8" image={null} styles={{ image: { display: "none" } }} description={<div className="mx-auto max-w-md"><p className="text-lg font-semibold text-ink">{title}</p>{children && <div className="mt-1 text-muted">{children}</div>}</div>}>{action}</AntEmpty>;
export function Failure({ error, retry }: { error: unknown; retry?: () => void }) {
  const e = error instanceof ApiError ? error : null;
  const [icon, title, text] = e?.status === 403 ? [<Lock key="i" />, "You do not have access to this", e.permission ? <>Ask an administrator for the permission <code className="num rounded-sm bg-surface-2 px-1">{e.permission}</code>.</> : "Ask an administrator for access."]
    : e?.status === 404 ? [<Search key="i" />, "This record was not found", "It does not exist, or it belongs to a branch you cannot see."]
      : [<AlertTriangle key="i" />, "This could not be loaded", <>{e?.message ?? "Something went wrong on this page."}{e?.requestId && <span className="num mt-1 block text-xs">Reference {e.requestId}</span>}</>];
  return <div role="alert"><Result icon={<span className="text-[28px] text-muted">{icon}</span>} title={<h1 className="text-lg font-semibold">{title}</h1>} subTitle={text} extra={retry && !(e && [403, 404].includes(e.status)) ? <Button onClick={retry}><RefreshCw />Try again</Button> : undefined} /></div>;
}
/** Shows the right state of a query, and its content once it has any. */
export function Loaded<X>({ q, children, rows }: { q: { data: X | undefined; error: unknown; isPending: boolean; refetch: () => unknown }; children: (d: X) => ReactNode; rows?: number }) { if (q.data !== undefined) return <>{children(q.data)}</>; if (q.error) return <Failure error={q.error} retry={() => void q.refetch()} />; return <Skeleton {...(rows ? { rows } : {})} />; }
