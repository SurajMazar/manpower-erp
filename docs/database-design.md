# Database design

PostgreSQL 16. The files in `apps/api/migrations` are the source of truth and only ever add. `apps/api/src/db/secure.sql` holds the
rules below; it is applied again after every migration and can run any number of times. `erp-api migrate` does both.

## Conventions

- UUID primary keys, `created_at`, `updated_at`, `created_by`.
- Every tenant table has `org_id NOT NULL`. Foreign keys default to `RESTRICT`.
- Money is `numeric(20,4)`; exchange rates are `numeric(20,8)`. Money is text in JSON and `Decimal` in Rust, never a floating-point number.
- Dates without a time are `date`, always stored in AD. Nepali BS dates are a display conversion.

## What the database itself guarantees

| Rule | Mechanism |
| --- | --- |
| No reads or writes across organizations | Row-level security on every table with `org_id`, applied to role `erp_app` |
| No reference to another organization's row | `assert_same_org` trigger on every tenant foreign key (foreign keys bypass RLS) |
| One passport number per organization | Unique `(org_id, number_hash)`; the number is encrypted, the hash is a keyed blind index |
| Custody history cannot change | Trigger rejects update and delete; sequence unique per passport; transition validated on insert |
| Current custody equals the latest event | Maintained by the insert trigger; direct edits are rejected |
| A posted voucher balances and is frozen | Deferred balance trigger and immutability trigger |
| No posting into a locked period or closed year | Trigger on posting |
| LT number is unique per issuing authority | Unique `(org_id, issuing_authority, lt_number)` |
| A published workflow version is frozen | Trigger on `workflow_versions` |
| Audit log is append-only | `erp_app` has no update or delete grant, plus a trigger for every role |

## Roles

| Role | Used by | Rights |
| --- | --- | --- |
| owner | migrations only | Owns the schema |
| `erp_app` | request handling | Data manipulation under row-level security, no DDL |
| `erp_system` | sign-in lookup and worker | Same grants, may cross organizations; never used with request-supplied table names |

The passwords of `erp_app` and `erp_system` are set by the operator. A missing `app.org_id` gives no rows, not all rows.

## Deleting

Records are archived. A candidate can be erased on request: personal fields and files are removed, the record number, custody
history and accounting entries stay. A legal hold prevents erasure. Nothing posted is ever deleted.

## Changing the schema

Add a numbered file, never edit an applied one. A release may run with the schema of the next one, so drop a column only in a
later release than the one that stops using it. New tables with `org_id` are protected by `secure.sql` without further work; the
security tests fail when a table is left open.
