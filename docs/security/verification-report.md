# Security verification report

1 January 2027, first version. Made by the developers, not by an independent party.

**Result: ready for a trial with invented data. Not ready for real people's data** until risks 1, 2 and 10 of the [register](security-risk-register.md) are closed.

## Checked automatically

| Check | Result |
| --- | --- |
| Unit tests (domain, API, desktop) | 47 passed |
| Integration tests against PostgreSQL and Redis | 34 passed: security 10, recruitment 9, platform 9, accounting 6 |
| Journeys in the browser | 15 passed |
| Backup, restore, comparison of 88 tables, ledger, files, damaged backup | Passed |
| `cargo clippy`, `eslint`, `tsc` | No warnings |
| `pnpm audit` | Nothing known, after forcing newer versions of `tar` and `sharp` |
| `cargo deny` | Passed with the exceptions written in `deny.toml` (register 7 and 8) |
| Rights of office pages in the desktop app (macOS) | 10 of 10 as intended |

What each test attacks is in [security-testing.md](security-testing.md). CI repeats all of it, and adds CodeQL, Gitleaks, Trivy and a start of the production setup.

## Checked by hand

Staff, portal and public pages at 1440 and 390 pixels, and the main ones at 1280, 1024 and 768, with an automatic check for accessibility (WCAG 2.2 AA rules of axe): no findings left.
Loading, error, offline, refused, very long names, keyboard only, the dialog for a fresh confirmation with a wrong and a right code, the picture preview, and the spoken summary in Chrome.

## Found and repaired on the way

| Problem | Repair | Shown by |
| --- | --- | --- |
| Finished exports could not be opened after changing the storage | Each export remembers where it is | `storage_moves_are_verified_and_can_be_undone` |
| Some wrong requests were answered with plain text instead of the usual error | One form for all errors | Unit test in `http.rs` |
| Known problems in packages of the voice library | Newer versions | `pnpm audit` |
| A release would have been taken back, because the worker had no health check | It has one | Smoke test in CI |
| The voice engine would have come from a foreign server | It is served by the app | By hand |

## Code scanning (CodeQL)

The first scan gave 17 alerts. Each place was read; none is a hole. Eleven are fixed values in tests, which are not part of the program. Four are
JSON that is read into fixed structures which refuse unknown fields. Two were harmless and were written differently.

## Not checked

Real Gmail, S3, GCS, ClamAV, CAPTCHA and identity providers. Load and failure of the server under many users. Windows beyond building. Restoring at a second place. A release to a real server.

## Open

No known hole of high weight in the code. Everything else, with its weight and who should act, is in the [risk register](security-risk-register.md).
