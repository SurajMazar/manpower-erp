# When something happens

**Roles**: one person leads, one writes down times and facts, one speaks with people outside. Name them before you need them.

| Step | What to do |
| --- | --- |
| 1. Judge | High: passports, personal data or money are affected, or an administrator's account. Everything else is normal |
| 2. Stop it | Suspend the account or sign it out everywhere (`/app/users`). Remove a connection (`/app/settings`). If in doubt, stop the proxy: the data stays |
| 3. Keep evidence | Export the audit log, save the container logs, make a backup. Change nothing before |
| 4. Repair | Close the hole, change the keys it touched, restore if data is damaged |
| 5. Tell | People affected and authorities as the law asks. Let a lawyer decide what and when |
| 6. Learn | Cause, what worked, one test that would have caught it, an entry in the risk register |

**Changing keys**

- `DATA_KEYS`: put the new one first and keep the old one. Values are written with the new key when they change.
- `SIGNING_KEY`: change it and restart. Open file links and form tokens stop working; people load the page again.
- `INDEX_KEY`: must stay. Changing it breaks the search for passport numbers until they are all indexed again, for which there is no tool yet.
- Database and Redis passwords: change in PostgreSQL and in `.env`, restart.
- Everyone out: `update sessions set revoked_at = now() where revoked_at is null`.

**Missing passport**: record it as lost (the responsible people are told), look at its custody history, count the location it was last in, inform the candidate and the authority.
