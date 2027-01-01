# Database design

PostgreSQL 16. The Drizzle schema in `apps/api/src/db/schema` is the source of truth; migrations are
generated from it. `apps/api/src/db/secure.sql` is re-applied after every migration and is idempotent.

## Conventions

- UUID primary keys, `created_at`, `updated_at`, `created_by`.
- Every tenant table has `org_id NOT NULL`. Foreign keys default to `RESTRICT`.
- Money is `numeric(20,4)`; exchange rates are `numeric(20,8)`. JavaScript numbers never hold money.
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
