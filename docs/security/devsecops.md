# Checks while developing

| When | What |
| --- | --- |
| Pull request and `main` | Clippy and ESLint without warnings, types, unit and integration tests, browser journeys, backup and restore, both images started behind the proxy |
| Same, and every Monday | `cargo deny` (known problems, licences, sources), `pnpm audit`, Gitleaks over the whole history, CodeQL, Trivy on the images |
| Release | Images by digest, SBOM, signed provenance, approval of a person before deployment |

- Actions and base images are pinned to a checksum; Dependabot proposes updates. Scanner images in CI follow their newest version on purpose.
- Workflows may only read the code unless a job says otherwise. Pull requests from others get no secrets.
- Install scripts of npm packages are blocked except for two that need them.
- `scripts/secret-check.sh` compares the values in `.env` with the files in Git before a push.
- Turn on branch protection for `main`: a review and green checks.
