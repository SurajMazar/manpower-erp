# Accounting

Threats: payments to oneself, changed books, double posting, back-dated entries, hidden refunds.

- Entering, approving, posting and closing are separate permissions. The author never approves, whatever their role is.
- Posted vouchers, closed periods and used posting rules are protected by database triggers. Changes appear as reversals with a reason.
- A refund cannot exceed what was received, an allocation cannot exceed what is open. Both are checked under locks.
- Exports of accounts need their own permission and are logged.
- `ledger_check` runs every night and reports differences that the application could not have caused.

Online payments are not built. If they are added: signed calls only, each event once, amount and currency compared with our own record.

Tests: `apps/api/tests/accounting.rs`.
