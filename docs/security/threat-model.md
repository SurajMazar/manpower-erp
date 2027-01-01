# Threat model (STRIDE)

Borders: internet → proxy → web app and API → database, Redis and files; API → mail, storage and identity services; desktop app → office pages.

| | Threat | Answer | Shown by |
| --- | --- | --- | --- |
| S | Guessing or stuffing passwords | Argon2id, limits per address and per account, growing delay, same answer for unknown accounts, CAPTCHA after failures when configured | `guessing_passwords_is_limited` |
| S | Stolen password of an administrator | Second factor is mandatory and cannot be skipped by calling the API directly | `administrators_cannot_sign_in_without_a_second_factor` |
| S | Reused one-time code or link | Each code and link works once | same, `invitations_and_resets_use_single_links` |
| S | Account taken over through single sign-on | Never links by email address alone | `single_sign_on_never_creates_or_merges_accounts` |
| T | Changing custody, vouchers, workflows or the audit log | Database triggers refuse it, for every role of the application | `passport_custody_is_complete_and_cannot_be_rewritten`, `a_voucher_is_balanced_…`, `published_workflows_keep_their_version` |
| T | Writing from another website | Origin check, token per session, `SameSite` cookie | `other_sites_cannot_act_for_a_signed_in_person` |
| T | Sending fields that are not meant to be set | Unknown fields are refused, not ignored | `rejects_unknown_system_and_fixed_fields` |
| R | "It was not me" | Audit entry with person, time, address and request number; fresh confirmation for sensitive actions | `organizations_and_branches_are_separate` |
| I | Reading another office's, branch's or person's records | Reach in every query, row-level security, 404 instead of 403 for records out of reach | same, `candidates_see_only_their_own_records` |
| I | Guessing or sharing a file address | Signed link, 60 seconds, bound to the session | `uploads_are_checked_and_links_expire` |
| I | Passport numbers in lists, logs, labels, speech | Masked, encrypted, each reading is logged; labels carry our own number | `passport_custody_…` |
| I | Formulas in exported tables | Cells that start like a formula are escaped | `exports_are_private_files_with_safe_cells` |
| D | Huge files, images that explode, endless lists | Limits on size, dimensions, page size, rows, time; decoding stops before it starts | `uploads_are_checked_…`, `oversized_dimensions_are_refused_before_decoding` |
| D | Flooding | Limits per address and person for sign-in, forms and files. A flood at network level needs a service in front | – |
| E | Giving oneself rights | Nobody changes their own access or gives more than they hold | `nobody_raises_their_own_rights` |
| E | The server fetching internal addresses (SSRF) | Storage and mail addresses must be public; our own calls do not follow redirects | `internal_addresses_are_refused` |
| E | A harmful page in the desktop window | Only the office's address opens; it may show notices, set the number and print | `apps/desktop/test/boundary.mjs` |

What remains open is in the [risk register](security-risk-register.md).
