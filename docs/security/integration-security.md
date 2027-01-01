# Integrations

- Passwords and tokens are encrypted, never sent back to the browser ("set" or "not set" is all it learns) and need a fresh confirmation to change.
- Addresses for storage and mail must be public and use encryption in production, so that settings cannot be used to reach internal services. Our own calls do not follow redirects.
- The mailbox connection can only read. It belongs to one person; colleagues and administrators do not see it. Only headers and a short excerpt are stored.
- Sign-in with OpenID Connect checks signature, issuer, audience, expiry and nonce.
- Mail settings and mailboxes can be removed, which deletes their secret. A storage connection stays, because files may still be there; take away its key at the provider.
