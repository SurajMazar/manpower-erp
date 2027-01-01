import type { Tone } from "@/design-system";

export type Condition = { field: string; op: string; value: string };
export type Stage = { key: string; name: string; kind: string; x: number; y: number; sla_hours: number | null; required_fields: string[]; required_documents: string[]; gates: string[]; tasks: { title: string; due_days: number }[]; notify_candidate: boolean };
export type Arrow = { from: string; to: string; label: string; requires_approval: boolean; condition: Condition | null };
export type Graph = { stages: Stage[]; transitions: Arrow[] };
export type Version = { stages: { key: string; name: string; kind: string; leg: unknown }[]; id: string; version: number; status: string; published_at: string | null; active_applications: number; graph: Graph };
export type Workflow = { id: string; name: string; country: string | null; is_default: boolean; versions: Version[] };

export const KINDS: Record<string, [string, Tone]> = { start: ["Start", "info"], normal: ["Step", "muted"], selected: ["Selected, counts as a taken place", "ok"], deployed: ["Deployed, final", "ok"], rejected: ["Rejected, final", "danger"], withdrawn: ["Withdrawn, final", "warn"] };
export const GATES: Record<string, string> = { demand_approved: "The demand is approved", capacity_available: "The demand has a free place", passport_valid: "The passport is valid long enough", passport_in_office: "The passport is in the office", interview_passed: "An interview was passed", medical_fit: "The medical result is fit and valid", training_completed: "The training is finished", visa_approved: "The visa is approved", contract_signed: "The contract is signed", ticket_booked: "A ticket is booked" };
