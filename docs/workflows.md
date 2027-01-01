# Workflows

**Recruitment.** A workflow is a graph of steps, drawn in `/app/workflows`. Each step has an owner role, a time limit and
requirements, such as a verified passport or an active contract. Connections can carry conditions and can need approval by another person.

- A draft is checked before publishing: one start, at least one departure step, no step that cannot be reached, no unknown conditions, and no departure without the check of the demand.
- Publishing freezes the version. Running applications stay on theirs.
- The migration tool shows where each application would go, needs a target for every step, and records each move.
- A move checks the requirements at that moment and names what is missing. History cannot be edited.

**Demand.** Draft → internal review → approved → submitted to government → approval recorded (with letter, LT number, dates and
quota) → vacancies can be published. Recording an approval needs its evidence. Places are counted under a lock.

**Passport.** Received → in office → dispatched (approved by a second person when Settings → Passport custody asks for it) → acknowledged → returned, or handed to the owner. Every event
names who, when, where and why. The database refuses an event that does not fit the last one. A lost or damaged passport alerts the responsible people at once.

**Document.** Uploaded → security check → pending review → verified or rejected. A file that fails the check stays in quarantine.

**Voucher.** See [accounting-rules.md](accounting-rules.md).

**Privacy request.** Received from the portal or entered by staff → copy prepared or data erased → closed with an outcome.
