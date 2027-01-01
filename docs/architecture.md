# Architecture

A modular monolith: one Rust program that runs as the API or as the worker, one web app, and a thin desktop shell.

```
Browser ─┐                 ┌─► Next.js (website, portal, staff app)
Desktop ─┼─► proxy (Caddy) ─┤
Public  ─┘                 └─► erp-api serve ──► PostgreSQL 16 (row-level security per organization)
                                      │      ├─► Redis (limits, live events, short-lived locks)
                               erp-api worker └─► file storage (disk, S3, R2, S3-compatible, GCS)
                                      └─► SMTP, Gmail, ClamAV
```

| Folder | Holds |
| --- | --- |
| `crates/domain` | Definitions without input or output: record types, permissions and roles, workflow graph, Nepali calendar, money, passport lines |
| `apps/api` | All rules, authorization, storage, jobs and integrations (Axum, SQLx, Tokio) |
| `apps/web` | Website `/`, candidate portal `/portal`, staff app `/app` (Next.js, React). Shows what the API allows |
| `apps/desktop` | Tauri 2 window for the same web app, with tray, notices and links |
| `deploy` | Images, Compose file, proxy, release and smoke scripts |

## Decisions

1. **Record types are declared once.** Employers, interviews, medicals, visas, complaints and similar records are data plus a
   status. `crates/domain/src/resources.rs` declares their fields, states and permissions. The API derives validation, filters,
   masking, reach, transitions and audit entries from it (`engine.rs`), and the web app reads the same declaration from `/meta`.
   There is one path on which authorization has to be right.
2. **High-risk parts are written by hand**: sign-in, roles, passport custody, documents, approvals, applications, accounting,
   storage. The general write path cannot reach their tables.
3. **Every request runs in a transaction for one organization.** `App::tx` sets `app.org_id`. Row-level security hides rows of
   other organizations even when a query forgets a filter.
4. **History is kept by the database.** Triggers, not conventions, protect custody events, posted vouchers, published workflow
   versions and the audit log.
5. **Side effects wait for the commit.** Notices, email and exports are rows in `jobs`, written in the same transaction as the
   change. Accounting entries are written directly in that transaction, so a receipt and its voucher can never disagree.
6. **The queue is in PostgreSQL** (`for update skip locked`), not in Redis, so that a job exists exactly when its change does.
7. **A published workflow is one frozen JSON document per version.** Applications point at a version. Only the migration tool moves them.
8. **The web app and the API share one address.** The session cookie stays first-party and is never readable by scripts.

## API

- Base `/api/v1`. Lists answer `{items, total, page, pageSize}` and take `q`, `sort`, `page`, `pageSize` (at most 100) and `filter[field]`.
- Errors are `{code, message, fields, requestId}`: 401 not signed in, 403 not allowed or `step_up_required`, 404 also for records
  outside one's reach, 409 conflict, 422 fields, 429 too many attempts. Internal details are only in the log.
- A status changes through `POST …/transition` or a named action, never through an update.
- Writes need the `x-csrf-token` of the session. Critical writes accept an `idempotency-key`. Updates send the version they saw.
- `erp-api contracts` prints the record types, permissions and countries as JSON. There is no OpenAPI document.
- Every address is listed next to its requirement in [requirements-traceability.md](requirements-traceability.md).

## Flow of the business

```
organization ─► branches, users, roles ─► audit
candidates ─► passports ─► custody
    └─► documents ─► storage
employers ─► demands ─► approval and LT number ─► vacancies ─► applications ─► interviews
applications ─► medical, training, visa, contract ─► travel ─► departure ─► welfare
fiscal years ─► accounts ─► vouchers ◄─ invoices, receipts, refunds ─► statements
```

## Known limits

One PostgreSQL server holds everything; see [backup and recovery](security/backup-recovery.md). Files pass through the API, which
keeps checks in one place and limits uploads to 25 MB. Several API processes can run side by side; the worker may too, because jobs are locked one by one.
