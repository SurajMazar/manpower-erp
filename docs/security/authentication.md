# Authentication

- **Passwords**: Argon2id (19 MiB, 2 rounds), at least 12 characters, not the email address or a very common one. Stored only as a hash.
- **Limits**: 50 attempts per network address and 10 per account in 15 minutes, plus a growing delay. Accounts are not locked, so nobody can lock out a colleague.
- **Second factor**: authenticator app, ten recovery codes, or a code by email. Mandatory for administrators, who cannot use email codes. Any account can be told to use one.
- **Sessions**: a random token, stored as a hash, in an `HttpOnly`, `Secure`, `SameSite=Lax` cookie. Nothing is in `localStorage`. 60 minutes without
  activity and 12 hours in total by default. A new password, a suspended account or "sign out everywhere" ends them at once.
- **Fresh confirmation**: changing rights, second factors, protected settings, mail, storage or connections, reversing vouchers, locking periods, closing or reopening a year, releasing a file from quarantine, correcting custody and answering privacy requests need a code or password from the last 10 minutes.
- **Links** for invitation, activation and reset: random, stored as a hash, used once, sent after `#` so that they do not reach server logs. A password is never emailed.
- **Single sign-on**: OpenID Connect with PKCE, `state` and `nonce`. A person links it while signed in. It never creates a staff account and never joins accounts by email address.
- **Candidates** have their own sign-in and can never open staff pages or calls.

Losing the phone: recovery code, or an administrator resets the factor (logged, the person is told by email). The last administrator without codes
needs someone with access to the database; keep recovery codes in a safe.
