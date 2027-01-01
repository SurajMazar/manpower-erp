"use client";
import { str, type Rec } from "@/lib/api";
import { addDays, date, number, today } from "@/lib/format";
import { Badge, Empty, Loaded, PageHeader, Panel, Table } from "@/components/ui";
import { useApi, useMe, useMeta } from "@/lib/session";
export default function RegisterPage() {
  const q = useApi<{ items: Rec[] }>("/lt-register"), { view } = useMe(), meta = useMeta().data;
  const left = (r: Rec) => { const v = str(r.valid_until), t = today(); return v < t ? <Badge tone="danger">Expired</Badge> : v <= addDays(t, 30) ? <Badge tone="warn">Ends soon</Badge> : <Badge tone="ok">Valid</Badge>; };
  return <><PageHeader title="Approval register" sub="Approvals the office recorded from the letters it received. The system does not contact the authority." /><Panel flush><Loaded q={q}>{(d) => d.items.length ? <Table caption="Approvals" rows={d.items} rowKey={(r) => str(r.id)} href={(r) => `/app/r/demands/${str(r.demand_id)}`} columns={[{ key: "n", label: "LT number", cell: (r) => str(r.lt_number) }, { key: "s", label: "State", cell: left }, { key: "d", label: "Demand", cell: (r) => str(r.number) }, { key: "e", label: "Employer", cell: (r) => str(r.employer) }, { key: "j", label: "Job", cell: (r) => str(r.job_title) }, { key: "c", label: "Country", hideBelow: "lg", cell: (r) => meta?.countries.find((c) => c.value === r.country)?.label ?? str(r.country) }, { key: "w", label: "Workers", align: "end", cell: (r) => number(r.approved_workers) }, { key: "a", label: "Approved", hideBelow: "lg", cell: (r) => date(r.approved_on, view) }, { key: "v", label: "Valid until", cell: (r) => date(r.valid_until, view) }]} /> : <Empty title="No approvals recorded">Open a demand to record a submission and its decision.</Empty>}</Loaded></Panel></>;
}
