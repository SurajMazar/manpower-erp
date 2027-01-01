# Security tests

| Attack | Test |
| --- | --- |
| Records of others by number (IDOR), other branch, other organization | `security: organizations_and_branches_are_separate`, `candidates_see_only_their_own_records`; `e2e: access` |
| Raising one's rights | `security: nobody_raises_their_own_rights` |
| Going around the second factor, reusing a code | `security: administrators_cannot_sign_in_without_a_second_factor` |
| Guessing, finding out who has an account | `security: guessing_passwords_is_limited`; `e2e: access` |
| Old sessions and links | `security: sessions_end_when_they_should`, `invitations_and_resets_use_single_links` |
| Requests from other sites | `security: other_sites_cannot_act_for_a_signed_in_person` |
| Files: wrong type, scripts, size, path, foreign link, malware | `security: uploads_are_checked_and_links_expire`; `platform: the_virus_scanner_decides_and_its_absence_is_not_a_pass` |
| Export without permission, formulas | `platform: exports_are_private_files_with_safe_cells` |
| Two people move the same passport; same passport twice; changed history | `recruitment: passport_custody_is_complete_and_cannot_be_rewritten` |
| Overselling places at the same moment | `recruitment: places_cannot_be_oversold_at_the_same_moment` |
| Unbalanced voucher, own approval, closed period, posting twice | `accounting: …` |
| Extra fields, lost updates, repeated requests | `domain: rejects_unknown_system_and_fixed_fields`; `recruitment: edits_do_not_overwrite_each_other_and_repeats_are_recognised` |
| Internal addresses | `api: internal_addresses_are_refused` |
| Office page reaching the computer | `apps/desktop/test/boundary.mjs` |

Payment callbacks are not tested because there are no payments. Nobody from outside has tested the system: have that done before real use.
