# Accounting rules

> These are general double-entry rules. Tax rates, statutory formats and the chart of accounts must be confirmed by a chartered
> accountant in Nepal before real use. The 13 % VAT rate is stored as an example and is switched off.

| Rule | Where it is enforced |
| --- | --- |
| Debit equals credit, at least two lines, no line on both sides | API and a deferred database trigger |
| The person who enters a voucher cannot approve it; above an amount from the settings two people approve. An office may let small vouchers through without approval; the default is none | API |
| A posted voucher and its lines never change. Corrections are reversals that point to the original | Database trigger |
| Nothing is posted into a locked period or a closed year | Database trigger |
| A receipt, payment or refund and its voucher are one transaction | API |
| A receipt cannot be allocated beyond the open amount of an invoice | API with row locks |
| Numbers are given at posting and have no gaps from cancelled drafts | Counter per organization |
| The same request sent twice posts once | `idempotency-key` |

**States.** Draft → submitted → approved → posted → reversed. A draft can be cancelled. A rejected voucher goes back with a reason.

**Calendar.** The fiscal year starts on 1 Shrawan. Dates are stored in AD and shown in BS or AD. Month lengths for 2000–2090 BS were
compared between two independent sources.

**Posting rules** decide the accounts for each business event, for example a service fee. They have a start date; changing one adds a
version, and old vouchers keep theirs.

**Currency.** Every line keeps the amount in its currency and in NPR at the rate of the day. Rates are entered by hand.

**Closing** moves income and expense to retained earnings in a closing voucher and locks the year. Reopening reverses that voucher
and needs its own permission and a reason.

**Bank statements** are imported as CSV. A line is matched automatically only when amount, direction and a close date fit exactly one
entry. Everything else waits for a person.

**Checks.** Each night `ledger_check` recomputes the balance of every voucher and the paid amount of every invoice. `erp-api check-ledger` does it at any time.

**Not included:** payroll, depreciation, stock, IRD e-billing, consolidated accounts.
