"use client";
import { useRouter, useSearchParams } from "next/navigation";
import { useState } from "react";
import { query } from "@/lib/api";
import { DocumentList } from "@/components/documents";
import { Input, PageHeader, Select } from "@/components/ui";
export default function DocumentsPage() {
  const p = useSearchParams(), router = useRouter(), status = p.get("status") ?? "", scan = p.get("scan") ?? "", [q, setQ] = useState(p.get("q") ?? ""), go = (n: Record<string, string>) => router.replace(`/app/documents${query({ status, scan, q, ...n })}`);
  return <><PageHeader title="Documents" sub="Files of every record. New files wait here until someone checks them." /><form className="mb-3 flex flex-wrap gap-2" onSubmit={(e) => { e.preventDefault(); go({ q }); }}><Input type="search" aria-label="Search documents" placeholder="Search by title, then press Enter" className="w-full sm:w-72" value={q} onChange={(e) => setQ(e.target.value)} /><Select aria-label="Check status" className="w-auto" value={status} onChange={(e) => go({ status: e.target.value })} empty="Any status" options={[{ value: "pending", label: "Waiting for a check" }, { value: "verified", label: "Verified" }, { value: "rejected", label: "Rejected" }, { value: "expired", label: "Expired" }]} /><Select aria-label="Security check" className="w-auto" value={scan} onChange={(e) => go({ scan: e.target.value })} empty="Any security result" options={[{ value: "quarantined", label: "In quarantine" }, { value: "infected", label: "Blocked" }, { value: "clean", label: "Safe" }]} /></form><DocumentList key={`${status}${scan}${p.get("q")}`} path={`/documents${query({ status, scan, q: p.get("q") })}`} showOwner initial={p.get("id")} /></>;
}
