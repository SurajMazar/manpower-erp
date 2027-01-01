# Risk register

| # | Risk | Weight | Now | What to do | Who |
| --- | --- | --- | --- | --- | --- |
| 1 | No independent penetration test | High | Own tests only | Test by others before real data | Office |
| 2 | Rules for tax, foreign employment and privacy were not checked by professionals | High | Marked as examples | Chartered accountant and lawyer in Nepal | Office |
| 3 | One server, daily backup: up to a day can be lost | Medium | Tested restore | Continuous archiving, second server | Operator |
| 4 | An operator with the owner's password could change the audit log | Medium | The application cannot | Copy the log elsewhere | Operator |
| 5 | Desktop installers are not signed | Medium | Not for distribution | Certificates of Apple and for Windows | Office |
| 6 | Names of storage and mail servers are checked when saved. A name could later point to an internal address | Low | Needs an administrator with a fresh confirmation | Check again on connecting, or limit outgoing traffic at the firewall | Developers |
| 7 | `quick-xml` 0.38 has two known ways to slow it down (RUSTSEC-2026-0194, -0195) | Low | Only reads the citation styles that the PDF library ships with; no input reaches it | Update when Typst does | Developers |
| 8 | `chrono` and other packages are no longer maintained. No known hole | Low | Watched by `cargo deny` and `cargo audit` | Move to `jiff` or `time` when SQLx and the others allow it | Developers |
| 9 | The voice is downloaded from Hugging Face, which sees the address of the visitor | Low | Off by default | Keep a copy on the own server | Office |
| 10 | Real services (Gmail, S3, ClamAV, identity providers) were only imitated | Medium | Same protocol in tests | Try each one before relying on it | Operator |
| 11 | No tool to index passport numbers again with a new `INDEX_KEY` | Low | Key must stay | Write the tool | Developers |
