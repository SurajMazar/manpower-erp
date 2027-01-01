# Authorization

A right is a permission (`passport.move`) with a reach: own, assigned, department, branch or organization. Roles bundle rights. Single rights can be added to or
taken from a person. The API checks the permission and puts the reach into the SQL of every list, record and export. The web app hides buttons only for convenience.

- A record out of reach answers 404, as if it did not exist.
- Nobody changes their own roles or gives a right, or a wider reach, than they hold.
- Two people are needed for vouchers, approvals of stage moves and, if switched on, passport dispatches. The roles *Accountant* and *Finance Manager* are separate for that reason.
- Protected fields have their own permission and are masked without it, also in exports and searches.
- Administrators of the system get no access to money or passports through their role. The first account of an office (superadministrator) may do everything and should be used rarely.
- Background jobs run with the rights of the person who started them, read again at that moment.

The list of permissions and starting roles is in `crates/domain/src/permissions.rs`. A test checks that duties stay apart.
