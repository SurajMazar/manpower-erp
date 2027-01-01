# Security overview

| Question | Answer |
| --- | --- |
| What is worth protecting? | Passports and who holds them, personal and medical data, money, the record of who did what |
| Who may attack? | Strangers on the internet, candidates curious about others, staff who go beyond their job, a stolen staff account or laptop |
| What holds if one layer fails? | The API checks permission and reach; the database separates organizations and protects history; files need a signed link bound to a session |

Principles: refuse by default, check on the server, give the smallest right, keep two people for money, encrypt what hurts most, never
delete history, say nothing about why a sign-in failed.

| Topic | Document |
| --- | --- |
| Threats and answers | [threat-model.md](threat-model.md) |
| Kinds of data | [data-classification.md](data-classification.md) |
| Signing in, rights, separation | [authentication.md](authentication.md), [authorization.md](authorization.md), [tenant-isolation.md](tenant-isolation.md) |
| Parts of the system | [document-security.md](document-security.md), [database-security.md](database-security.md), [api-security.md](api-security.md), [accounting-security.md](accounting-security.md), [integration-security.md](integration-security.md), [storage-security.md](storage-security.md), [desktop-security.md](desktop-security.md) |
| Running it | [audit-logging.md](audit-logging.md), [devsecops.md](devsecops.md), [backup-recovery.md](backup-recovery.md), [incident-response.md](incident-response.md) |
| How sure are we? | [security-testing.md](security-testing.md), [security-risk-register.md](security-risk-register.md), [verification-report.md](verification-report.md) |

To report a problem see [SECURITY.md](../../SECURITY.md).
