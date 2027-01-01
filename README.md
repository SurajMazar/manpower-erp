# Manpower ERP

Software for manpower consultancies in Nepal that send people to work abroad: candidates, passports and who holds them, employer demands and
government approval, recruitment, visas, departure, welfare, and double-entry accounting with the Nepali calendar. It has a staff app, a website with
vacancies, a portal for candidates, and a desktop app.

![The home screen](docs/images/dashboard.webp)

| | |
| --- | --- |
| ![Passports](docs/images/passports.webp) | ![Pipeline](docs/images/pipeline.webp) |
| ![Trial balance](docs/images/trial-balance.webp) | ![Website](docs/images/website.webp) |

All names in the pictures are invented.

## State

Built and tested, not yet used by a real office. Before you put real people's data in:

- let a chartered accountant and a lawyer in Nepal check the tax, accounting, foreign employment and privacy rules,
- have someone independent test the security,
- try every outside service that you connect. Here they were only imitated.

[What is done, partly done and not built](docs/requirements-traceability.md) is listed with its tests and limits. Online payments, SMS, WhatsApp, payroll and
reading passports from photos are not built.

## Start

Node 24, pnpm 12, Rust and the PostgreSQL 16 programs are needed.

```bash
pnpm install && pnpm bootstrap
pnpm dev:api
pnpm dev:web
```

Open <http://localhost:3220>. Accounts and server setup: [docs/deployment.md](docs/deployment.md).

## What is special

- **Passports**: every hand-over is recorded and cannot be changed afterwards, not even by an administrator. Numbers are encrypted and masked.
- **Money**: one person enters, another approves. Posted vouchers are only ever reversed. Nepali fiscal years, BS and AD dates.
- **Workflow**: draw your own steps. Running applications keep the version they started with.
- **Pictures**: uploads are made smaller (1920 px, WebP, quality 82 by default; scans 2560 px, 88). Size, quality and format are settings with a live preview.
- **Separation**: offices and branches are separated by the API and again by the database.

## Made of

Rust (Axum, SQLx, Tokio), PostgreSQL 16, Redis, Next.js 16 with React 19, Ant Design 6 and Tailwind 4, Tauri 2. How the interface is built: [docs/design/design-system.md](docs/design/design-system.md).

| Command | Does |
| --- | --- |
| `pnpm test` | Unit and integration tests against PostgreSQL and Redis |
| `pnpm e2e` | Journeys in a browser |
| `pnpm lint`, `pnpm typecheck` | Static checks |
| `pnpm backup:drill` | Backs up, restores and compares |
| `pnpm trace` | Checks the list of requirements against the code |

## Documents

[Architecture](docs/architecture.md) · [Database](docs/database-design.md) · [Design](docs/design/design-system.md) · [Workflows](docs/workflows.md) ·
[Accounting](docs/accounting-rules.md) · [Integrations](docs/integrations.md) · [Deployment](docs/deployment.md) · [Security](docs/security/overview.md) ·
[Verification report](docs/security/verification-report.md)

## Licence

No licence has been chosen yet. Until then the code may be read, but not used or changed without permission.
