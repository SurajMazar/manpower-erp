"use client";
import dynamic from "next/dynamic";
import { useParams } from "next/navigation";
import { Loaded, Skeleton } from "@/design-system";
import type { Workflow } from "@/features/workflows/graph";
import { useApi } from "@/lib/session";
const Builder = dynamic(() => import("@/features/workflows/builder").then((m) => m.Builder), { ssr: false, loading: () => <Skeleton rows={10} /> });
export default function WorkflowPage() { const { id } = useParams<{ id: string }>(), q = useApi<Workflow>(`/workflows/${id}`, { stale: 60_000 }); return <Loaded q={q} rows={10}>{(w) => <Builder key={w.versions.map((v) => `${v.id}${v.status}`).join()} w={w} reload={() => void q.refetch()} />}</Loaded>; }
