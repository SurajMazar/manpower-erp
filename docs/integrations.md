# Integrations

"Stand-in" means that the tests run against a local server that speaks the same protocol. It proves our side, not the other one.

| Service | How to set it up | Tried with |
| --- | --- | --- |
| SMTP | Settings → Outgoing mail. The password is encrypted and never shown again. "Send me a test message" checks it | Stand-in |
| Gmail (read-only) | Google Cloud project, OAuth client, redirect `PUBLIC_URL/api/v1/mailboxes/callback`, scope `gmail.readonly`; then `GMAIL_CLIENT_ID` and `GMAIL_CLIENT_SECRET`. Google has to verify the app before people outside your organization can use it | Stand-in |
| Single sign-on (OpenID Connect) | `OIDC_ISSUER`, `OIDC_CLIENT_ID`, `OIDC_CLIENT_SECRET`, redirect `PUBLIC_URL/api/v1/auth/oidc/callback`. People link it in their account first. It never creates accounts | Stand-in |
| S3, R2, S3-compatible | Settings → File storage. Allow only read, write, list and delete on one private bucket. R2: region `auto` and the account address | Stand-in |
| Google Cloud Storage | Same page, with the JSON key of a service account that may use one bucket | Not tried |
| ClamAV | `CLAMAV_ADDR=host:3310`. The Compose file contains it | Stand-in |
| CAPTCHA | `CAPTCHA_SITE_KEY`, `CAPTCHA_SECRET`, `CAPTCHA_VERIFY_URL` of a service with a `siteverify` address | Not tried |
| Kokoro voice | Nothing. People switch it on in their account. The browser downloads the voice once from Hugging Face | Real |

**Not built:** payment services (eSewa, Khalti, ConnectIPS, cards), SMS, WhatsApp, Viber, payroll, electronic signatures, OCR, airline
and government interfaces. When payments are added, only a signed call from the provider to our server may confirm one. A page that
the payer is sent back to proves nothing.

**Moving files between providers.** Add the target and test it → preview → start. Every file is copied and read back, and its checksum is
compared. Only a complete, verified move can be switched on. Rolling back points to the source again. Source files are not deleted.
