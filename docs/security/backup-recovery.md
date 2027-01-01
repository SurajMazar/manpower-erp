# Backup and recovery

**Proposal, to be agreed with the office:** lose at most 24 hours (RPO), be back within 4 hours (RTO). With a daily backup the first number cannot be
better. If a day is too much, add continuous archiving of PostgreSQL (WAL), which is not part of this repository.

**Backup.** On the server: `BACKUP_RECIPIENT=age1… sh backup.sh /backups`, daily by cron. It dumps the database, packs the files, encrypts both with
[age](https://age-encryption.org) and writes checksums. The server knows only the public key. Copy the folder to another place. Files in S3, R2 or GCS are not included: turn on versioning there.

**Keep separately:** the private key of age, `DATA_KEYS`, `INDEX_KEY`. A backup without `DATA_KEYS` cannot show passport numbers again.

**Restore.**

1. Start an empty database with the same version of the software, and create the roles (the Compose file does it).
2. `sh scripts/restore.sh <backup> <private key> <owner address of the database> <empty folder>`. It refuses damaged backups and targets that are not empty.
3. `erp-api migrate`, `erp-api check-ledger`, `erp-api check-files`.
4. Point the software at the new place, sign in, open a passport and a document.

**Practice.** `sh scripts/restore-drill.sh` does all of this with a throw-away database, compares the number of rows of every table, and checks the row protection, the ledger and the files. It runs in CI.
Do it every three months with a real backup, and write down how long it took.
