# Separation of organizations

1. The organization comes from the session, never from the request.
2. Each transaction sets `app.org_id`. Row-level security on every table with `org_id` shows and accepts only its rows. Without the setting there are no rows.
3. `erp_app` does not own the tables and cannot bypass these rules or change them.
4. A reference to a record of another organization is refused by a trigger, because foreign keys alone ignore row-level security.
5. Files are stored under the organization and opened through a row of the same organization. Live events go to one person.

The role `erp_system` may cross organizations. It is used for finding the account at sign-in, for the worker and for schedules, and never with a table or filter that comes from a request.

Tests: `organizations_and_branches_are_separate` tries reading, listing, changing, linking and exporting across organizations and branches. `every_table_of_an_organization_is_protected` reads the catalogue of PostgreSQL and fails when a table with `org_id` is open.
