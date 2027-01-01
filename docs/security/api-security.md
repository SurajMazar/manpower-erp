# API

| Risk | Answer |
| --- | --- |
| Cross-site requests | `Origin` must match, `x-csrf-token` is tied to the session, cookie is `SameSite=Lax` |
| Unknown or extra fields | Refused with 422 |
| Too much, too often | 4 MB for JSON, 25 MB for files, 100 rows per page, limits in Redis |
| Lost updates | The version a person saw is sent along; 409 if it changed |
| Sending twice | `idempotency-key` with a fingerprint of the request |
| Error messages that tell too much | A general text and a request number; details only in the log |
| Scripts in pages | Content Security Policy with a nonce, no inline scripts, React escapes text, Markdown without HTML |
| Framing, type guessing | `frame-ancestors`, `nosniff` |
| Fake addresses in `x-forwarded-for` | Only the last entry, and only from a proxy on a private address |

The web pages may also connect to Hugging Face, which is needed for the optional voice.
