# Deployment

## On your computer

You need Node 24, pnpm 12, Rust (the version in `rust-toolchain.toml`) and PostgreSQL 16 programs.

```bash
pnpm install && pnpm bootstrap     # local database and Redis, .env with random secrets, example office
pnpm dev:api                       # API and worker on 3210
pnpm dev:web                       # http://localhost:3220
node scripts/demo-data.mjs         # optional: fictional records
```

The example accounts are `admin`, `manager`, `recruiter`, `custodian`, `verifier`, `compliance`, `accountant`, `cashier`, `auditor` and
`pokhara`, all `@example.com`, with `DEMO_PASSWORD` from `.env`. `pnpm test`, `pnpm lint` and `pnpm e2e` run the checks.

## On a server

One Linux server with Docker, 4 GB of memory (ClamAV needs about half) and a domain name.

1. Copy `deploy/` to the server. `cp env.example .env && chmod 600 .env` and fill it in. Keep a copy of `DATA_KEYS` in a safe: without it
   passport numbers and stored passwords cannot be read again.
2. `docker compose run --rm migrate`
3. `docker compose run --rm api org-create my-office "My Office" admin@my-office.com "Name of the administrator"` prints a link that is valid for 72 hours.
4. `docker compose up -d --wait` and open the address. The administrator chooses a password and sets up a second factor.
5. Set up outgoing mail, branches, roles, document types, the chart of accounts and the website texts.
6. Set up [backups](security/backup-recovery.md) and try a restore before the first real record.

Only the proxy can be reached from outside. It gets its certificate by itself. Put the server behind a firewall that allows 80, 443 and your own SSH.

Use a secret manager where you have one: the containers only need the values as environment variables.

## Releases

`git tag v1.4.0 && git push origin v1.4.0` builds both images, scans them, adds an SBOM and a signed provenance record, and publishes them to
GitHub's registry. To deploy from GitHub, create an environment `production` with required reviewers, the variables `DEPLOY_HOST`
(`user@host`) and `DEPLOY_DIR`, and the secrets `DEPLOY_SSH_KEY` and `DEPLOY_KNOWN_HOSTS`. By hand: `sh release.sh 1.4.0` on the server.
It backs up (`BACKUP_COMMAND`), migrates, starts, waits for health and goes back to the previous version if that fails.

This path was checked up to the smoke test in CI. It has not been run against a real server yet.

## Watching it

`/healthz` says that the process runs, `/readyz` that it reaches PostgreSQL and Redis. Logs are JSON lines with a request number that people
see in error messages. Watch `/readyz`, free disk space, failed jobs (`/app/jobs`), and the age of the last backup. There is no metrics export.

## Desktop app

`pnpm --filter @erp/desktop build` makes the installer for the system it runs on. The first start asks for the address of the office.
For other people's computers the app has to be signed: set the `APPLE_*` secrets named in `desktop.yml`, and add a Windows certificate.
For updates create a key with `tauri signer generate`, store it in `TAURI_SIGNING_PRIVATE_KEY`, and set `UPDATER_PUBLIC_KEY` and `UPDATER_URL`.
Without these the app works but does not update itself.
