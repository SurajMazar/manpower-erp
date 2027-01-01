/** How each kind of record is best read. What is not listed here uses the plain table. */
export type Plan = {
  /** The field that says who or what the row is about, when that is not the record's own title. */
  lead?: string;
  /** Fields that the special cells already show. */
  drop?: string[];
  /** A day field: the list becomes an agenda under date headings. */
  agenda?: string;
  /** The states worth a board, in working order; the first view is the board when `board` is "first". */
  board?: "first" | "second";
  facts?: string[];
  intro?: string;
};
export const PLANS: Record<string, Plan> = {
  candidates: { intro: "Everyone who registered with the office, and how far each has come." },
  employers: { intro: "Companies abroad that hire through the office." },
  demands: { board: "second", facts: ["employer_id", "country", "workers"], intro: "Worker requests from employers and where each stands with the government." },
  vacancies: { board: "second", facts: ["category", "openings", "apply_by"], intro: "Jobs on the website. A vacancy needs an approved demand." },
  interviews: { lead: "application_id", agenda: "starts_at", intro: "Who meets whom, day by day." },
  medicals: { lead: "application_id", board: "second", facts: ["provider", "appointment_at", "expires_on"] },
  trainings: { lead: "application_id", board: "second", facts: ["course", "starts_on"] },
  visas: { lead: "application_id", board: "first", facts: ["country", "category", "expires_on"], intro: "Every visa file, by where it lies now." },
  contracts: { lead: "application_id", board: "second", facts: ["kind", "salary", "contract_months"] },
  travels: { lead: "application_id", agenda: "departs_at", drop: ["from_airport", "to_airport", "flight_no"], intro: "Flights by day of departure." },
  followups: { agenda: "due_on", lead: "candidate_id", intro: "Calls and visits promised to people abroad." },
  complaints: { lead: "candidate_id", board: "second", facts: ["category", "severity"] },
  tasks: { board: "first", facts: ["due_on", "priority"], intro: "Small jobs for people in the office." },
  appointments: { agenda: "starts_at" },
  tickets: { board: "second", facts: ["candidate_id", "priority"], intro: "Questions from candidates and visitors." },
  communications: { agenda: "happened_at", intro: "Calls, visits and messages that were written down." },
  incidents: { board: "second", facts: ["kind", "severity"], intro: "Security and privacy incidents and how they were handled." },
  expense_claims: { board: "second", facts: ["staff_id", "amount", "spent_on"] },
  leaves: { lead: "staff_id", board: "second", facts: ["kind", "starts_on", "ends_on"] },
  attendance: { lead: "staff_id", agenda: "day" },
  tax_rates: { intro: "Have rates confirmed by a qualified accountant before you switch them on." },
  pages: { intro: "Pages, questions and news of the public website." },
};
