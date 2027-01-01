# Documents

1. At most 25 MB. The type is read from the content. Allowed: PDF, JPEG, PNG, WebP, TIFF, BMP, Word and Excel without macros.
2. PDFs with scripts, embedded files or a password stay in quarantine. So does anything ClamAV does not call clean. In production a missing scanner means quarantine, not a pass. Infected files are not stored.
3. Pictures are decoded with limits and written again, which removes hidden data such as the place where they were taken.
4. Names are cleaned. The storage key is random and holds nothing about the person.
5. Opening needs a permission and a signed link for this session that ends after 60 seconds. The answer is not cached and runs in a sandbox.
6. Each version keeps its checksum. It is compared whenever the file is opened and in a weekly sample.
7. Verifying needs its own permission, and the record names the person. Someone who may upload and verify can verify their own upload; give the two rights to different people where that matters. Opening and downloading are logged.

Releasing a file from quarantine needs its own permission, a reason and a fresh confirmation.
