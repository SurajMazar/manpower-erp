# Database

- Three roles: the owner changes the schema and is only used by `erp-api migrate`; `erp_app` serves requests under row-level security; `erp_system` is described in [tenant-isolation.md](tenant-isolation.md).
- Values are always bound. Names of columns for sorting and filtering come from our own declarations, never from the request.
- Restricted fields are encrypted with AES-256-GCM and bound to their place, so a value copied into another row cannot be read. `DATA_KEYS` can hold several keys: put a new one first, old ones still read.
- Passport numbers are found through a keyed hash, so a copy of the database does not allow trying all numbers without the key.
- Triggers protect history (see [database-design.md](../database-design.md)).
- In the Compose setup the database has no open port and no way to the internet. Encrypt the disk of the server; the software does not do that.
