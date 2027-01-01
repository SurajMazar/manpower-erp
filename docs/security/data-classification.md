# Data classification

| Class | Examples | Handling |
| --- | --- | --- |
| Secret | Passwords, one-time secrets, mail and storage passwords, tokens | Hashed (Argon2id, SHA-256) or encrypted (AES-256-GCM, bound to their row). Never sent back, never logged |
| Restricted | Passport numbers, citizenship numbers, medical results, confidential documents | Own permission, masked in lists, every reading of a passport number and every opening of a document logged. Passport and citizenship numbers are also encrypted |
| Confidential | Names, contacts, contracts, accounting | Permission and reach |
| Internal | Workflows, branches, document types | Signed-in staff |
| Public | Published vacancies and pages | Website |

Logs hold request numbers, paths without query strings, status and user numbers. They never hold bodies. Spoken and desktop notices use only
the title of a notice, which is written without restricted data.

**How long to keep data is a decision of the office and the law.** The system keeps records until someone erases them on request.
Exports are deleted after 24 hours. Expired sessions and tokens are removed every night.
