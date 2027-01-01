"use client";
import { Segmented } from "antd";
import { useRouter, useSearchParams } from "next/navigation";
import { useEffect, useState } from "react";
import { DocumentList } from "@/components/documents";
import { Input, PageHeader, Select } from "@/design-system";
import { query } from "@/lib/api";
export default function DocumentsPage() {
  const p = useSearchParams(), router = useRouter(), status = p.get("status") ?? "", scan = p.get("scan") ?? "", open = p.get("id"), [q, setQ] = useState(p.get("q") ?? ""), go = (n: Record<string, string>) => router.replace(`/app/documents${query({ status, scan, q, ...n })}`, { scroll: false });
  useEffect(() => { if (open) router.replace(`/app/documents/${open}`); }, [open, router]); // older links carry the id in the query
  useEffect(() => { const t = setTimeout(() => { if (q !== (p.get("q") ?? "")) go({ q }); }, 300); return () => clearTimeout(t); });
  return <><PageHeader title="Document library" sub="Files of every record. New ones wait here until someone has looked at them." /><div className="mb-3 flex flex-wrap items-center gap-2"><Segmented aria-label="Check" value={status} onChange={(v) => go({ status: v })} options={[{ value: "", label: "All" }, { value: "pending", label: "To check" }, { value: "verified", label: "Verified" }, { value: "rejected", label: "Rejected" }, { value: "expired", label: "Expired" }]} /><Input type="search" aria-label="Search documents" placeholder="Search by title" className="w-full sm:w-64" value={q} onChange={(e) => setQ(e.target.value)} /><Select aria-label="Security check" className="w-auto min-w-44" value={scan} onChange={(v) => go({ scan: v })} empty="Any security result" options={[{ value: "quarantined", label: "In quarantine" }, { value: "infected", label: "Blocked" }, { value: "clean", label: "Safe" }]} /></div><DocumentList key={`${status}${scan}${p.get("q")}`} path={`/documents${query({ status, scan, q: p.get("q") })}`} showOwner /></>;
}
