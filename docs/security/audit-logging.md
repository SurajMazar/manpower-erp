# Audit log

Recorded: sign-in and failures, changes of rights and settings, reading of restricted fields, opening and exporting of documents, refusals, custody, approvals,
posting, privacy requests, jobs of the system. Each entry has the person, time, address, request number, record and result, without secrets or restricted values.

Nobody can change or delete an entry through the application: `erp_app` has no such right, and a trigger refuses it. The owner of the database could. For
stronger proof, copy the log or the JSON output of the containers to a place that the operators of the server cannot change.

Look at `/app/audit` each week for refused requests, changes of rights, second factors that were reset, and exports.
