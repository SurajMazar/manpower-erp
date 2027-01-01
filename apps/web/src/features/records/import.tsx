"use client";
import { Upload } from "antd";
import { useState } from "react";
import { Button, Dialog, Note, toast } from "@/design-system";
import { Download, FileUp } from "@/design-system/icons";
import { api } from "@/lib/api";
import { useAct, type ResourceDef } from "@/lib/session";

export function Import({ def, close }: { def: ResourceDef; close: () => void }) {
  const [text, setText] = useState(""), [name, setName] = useState(""), [r, setR] = useState<{ valid: number; problems: { row: number; problem: string }[]; saved: boolean } | null>(null), { act, busy } = useAct();
  const cols = def.fields.filter((f) => !f.system && f.kind !== "ref" && f.kind !== "scores"), run = async (commit: boolean) => { const x = await act(() => api<NonNullable<typeof r>>("POST", `/import/${def.name}?commit=${commit}`, text)); if (x) { setR(x); if (x.saved) { toast(`${x.valid} ${def.plural.toLowerCase()} imported`); close(); } } };
  const template = () => { const a = document.createElement("a"); a.href = URL.createObjectURL(new Blob([`\uFEFF${cols.map((c) => c.name).join(",")}\n`], { type: "text/csv" })); a.download = `${def.name}-template.csv`; a.click(); };
  return <Dialog open wide onClose={close} title={`Import ${def.plural.toLowerCase()}`} description="Nothing is saved until every row is correct."><div className="grid gap-4"><div className="flex flex-wrap gap-2"><Button onClick={template}><Download />Empty template</Button><Upload accept=".csv,text/csv" maxCount={1} showUploadList={false} beforeUpload={(f) => { setName(f.name); setR(null); void f.text().then(setText); return false; }}><Button icon={<FileUp />}>{name || "Choose a CSV file"}</Button></Upload></div>{r && (r.problems.length ? <Note tone="warn"><p>{r.problems.length} {r.problems.length === 1 ? "row needs" : "rows need"} correction. {r.valid} are correct.</p><ul className="mt-2 max-h-52 overflow-y-auto">{r.problems.slice(0, 100).map((p) => <li key={p.row}>Row {p.row}: {p.problem}</li>)}</ul></Note> : <Note tone="ok">All {r.valid} rows are correct. They are not saved yet.</Note>)}<div className="flex justify-end gap-2"><Button onClick={close}>Cancel</Button>{r && !r.problems.length ? <Button look="primary" busy={busy} onClick={() => void run(true)}>Import {r.valid} rows</Button> : <Button look="primary" disabled={!text} busy={busy} onClick={() => void run(false)}>Check the file</Button>}</div></div></Dialog>;
}
