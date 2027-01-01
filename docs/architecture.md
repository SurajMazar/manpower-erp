# Architecture

## Assessment

The repository started empty. The platform is a **modular monolith**: one API process, one worker
process running the same code, one web app, and a thin desktop shell.

```
Browser ─┐                        ┌─ PostgreSQL 16  (row-level security per organization)
Desktop ─┼─► Next.js web ─► NestJS API ─┼─ Redis (queues, rate limits, live events)
Public  ─┘   (same-origin /api)   └─ Object storage (local disk or S3-compatible)
                                  NestJS worker ─ mail, notifications, schedules, migrations, exports
```

| Package | Responsibility |
| --- | --- |
| `packages/shared` | Permission catalogue, resource definitions, Zod schemas, money, Nepali calendar, MRZ parser. No I/O. |
| `apps/api` | All business rules, authorization, persistence, jobs and integrations. |
| `apps/web` | Staff ERP (`/app`), candidate portal (`/portal`), public website (`/`). Presentation only. |
| `apps/desktop` | Tauri 2 shell that opens the same web app and adds native notifications, tray and deep links. |

## Key decisions

1. **Resource definitions are shared.** Record types that are mainly data plus a status (employers,
   interviews, medicals, visas, complaints …) are declared once in `packages/shared/src/resources`.
   The API derives validation, filtering, field masking, scope checks, transitions, audit events and
   OpenAPI from that declaration; the web app derives its tables and forms from the same one. One
   enforcement path means one place to get authorization right.
2. **High-risk domains are hand-written**: authentication, roles, passport custody, documents,
   approvals, applications, accounting, storage. They do not go through the generic write path.
3. **Every query runs in a transaction with an organization context.** `Db.tx()` sets `app.org_id`;
   PostgreSQL row-level security rejects rows from other organizations even if a query forgets a filter.
4. **History is enforced in the database.** Custody events, posted vouchers, published workflow
   versions, stage history and audit logs are protected by triggers, not by convention.
5. **Side effects go through an outbox.** Domain code writes an event in its own transaction; the
   worker turns events into notifications and email. Accounting entries are the exception: they are
   posted in the same transaction as the business event, so the two can never disagree.
6. **Published workflow graphs are stored as one immutable JSON document per version**, because a
   graph is always read, validated and frozen as a unit. Applications point at a version.

## Requirement breakdown and dependencies

```
organization ─► users/roles ─► audit
      └─► branches ─► candidates ─► passports ─► custody
                          └─► documents ─► storage
employers ─► demands ─► approvals (LT) ─► vacancies ─► applications ─► interviews
applications ─► medical, training, visa, contracts ─► travel ─► deployment ─► welfare
fiscal years ─► accounts ─► vouchers ─► invoices, settlements ─► statements
everything ─► reports, notifications, exports
```

## Domain model (aggregates)

- **Organization**: branches, departments, staff, users, roles, settings, themes.
- **Candidate**: profile, contacts, consents, documents, passports.
- **Passport**: identity (encrypted number + blind index), custody events, dispatches, inventory checks.
- **Employer**: contacts, commercial terms, demands.
- **Demand**: checklist, approval package, LT number, vacancies, capacity.
- **Application**: workflow version, stage, stage history, interviews, medical, visa, contract, travel.
- **Ledger**: fiscal years, periods, accounts, vouchers, lines, posting rules, invoices, settlements.

## API design

- Base path `/api/v1`. Lists return `{ items, total, page, pageSize }` and accept `q`, `sort`,
  `page`, `pageSize` (maximum 100) and `filter[field]`.
- Errors return `{ code, message, fields?, requestId }`. Internal details are never returned.
- State changes are explicit: `POST /:resource/:id/transition`. Status cannot be set by an update.
- Critical writes accept an `Idempotency-Key` header.
- OpenAPI is served at `/api/docs` outside production and committed as `docs/openapi.json`.

## UI route map

| Area | Routes |
| --- | --- |
| Public | `/`, `/jobs`, `/jobs/[slug]`, `/process`, `/notices`, `/news`, `/faq`, `/contact`, `/p/[slug]` |
| Access | `/login`, `/activate`, `/forgot`, `/reset`, `/portal/register`, `/portal/login` |
| Portal | `/portal`, `/portal/profile`, `/portal/documents`, `/portal/applications`, `/portal/support` |
| ERP | `/app` dashboard, `/app/passports`, `/app/pipeline`, `/app/workflows`, `/app/accounting/*`, `/app/reports`, `/app/settings/*`, `/app/r/[resource]` and `/app/r/[resource]/[id]` |

## Roadmap

Phases follow the brief: foundation → candidates and passports → demands → recruitment → visa and
deployment → accounting → website and communications → desktop → hardening. The live status of every
requirement is in [requirements-traceability.md](requirements-traceability.md).

## Risks

| Risk | Response |
| --- | --- |
| Statutory rules (VAT, TDS, foreign employment) differ from the defaults | Rules are configuration; a qualified Nepali professional must confirm them before go-live. |
| No government API is known to be available | Approval and LT entry is manual and evidence-based. |
| A single PostgreSQL instance | Encrypted backups with a tested restore; RPO and RTO to be agreed with the business. |
