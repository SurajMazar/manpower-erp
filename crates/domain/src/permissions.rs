//! The permission catalogue and the starting roles. Permissions are checked by the API on every call.
use crate::resources;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How far a permission reaches. Ordered from narrowest to widest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope { Own, Assigned, Department, Branch, Org }

/// Permissions of the hand-written modules. Resource permissions are added from their definitions.
const BESPOKE: &[(&str, &str)] = &[
    ("dashboard.view", "See the dashboard"),
    ("user.view", "See user accounts"), ("user.invite", "Invite users"), ("user.update", "Change users, suspend and restore them"), ("user.revoke_sessions", "Sign users out"), ("user.reset_mfa", "Reset another user's second factor"),
    ("role.view", "See roles"), ("role.manage", "Create and change roles"), ("role.assign", "Give roles to users"),
    ("passport.view", "See passports"), ("passport.create", "Register passports"), ("passport.update", "Change passport details"), ("passport.verify", "Verify passports"), ("passport.view_sensitive_fields", "See full passport numbers"), ("passport.move", "Assign and change storage locations"), ("passport.checkout", "Check passports out and in"), ("passport.dispatch", "Dispatch passports"), ("passport.return", "Receive returned passports"), ("passport.approve_dispatch", "Approve passport dispatches"), ("passport.incident", "Report and resolve passport incidents"), ("passport.correct", "Record corrective custody events"), ("passport.inventory", "Count physical passports"), ("passport.export", "Export passport lists"),
    ("document.view", "See documents"), ("document.upload", "Upload documents"), ("document.download", "Download documents"), ("document.verify", "Verify or reject documents"), ("document.archive", "Archive documents"), ("document.view_confidential", "See confidential documents"), ("document.release", "Release quarantined files"), ("document.export", "Download document packets"),
    ("demand.approve_internal", "Approve demands internally"), ("demand.submit_government", "Record government submissions"), ("demand.record_approval", "Record government approvals and LT numbers"),
    ("vacancy.publish", "Publish vacancies"),
    ("application.view", "See applications"), ("application.create", "Create applications"), ("application.move", "Move applications between stages"), ("application.approve_move", "Approve stage moves"), ("application.assign", "Assign recruiters"), ("application.export", "Export applications"),
    ("workflow.view", "See workflows"), ("workflow.manage", "Edit and publish workflows"), ("workflow.migrate", "Move applications to another workflow version"),
    ("accounting.view", "See the ledger and vouchers"), ("accounting.account.manage", "Change the chart of accounts"), ("accounting.voucher.create", "Create vouchers"), ("accounting.voucher.approve", "Approve vouchers"), ("accounting.voucher.post", "Post vouchers"), ("accounting.voucher.reverse", "Reverse posted vouchers"), ("accounting.period.close", "Lock periods and close fiscal years"), ("accounting.rule.manage", "Change posting rules"), ("accounting.invoice.create", "Create invoices"), ("accounting.invoice.post", "Post invoices"), ("accounting.settlement.create", "Record receipts and payments"), ("accounting.refund", "Record refunds"), ("accounting.reconcile", "Reconcile bank statements"), ("accounting.export", "Export financial reports"),
    ("report.view", "Run operational reports"), ("report.export", "Export operational reports"),
    ("settings.view", "See settings"), ("settings.manage", "Change settings"), ("theme.manage", "Change themes"), ("integration.manage", "Change email and sign-in integrations"), ("storage.manage", "Change storage providers and migrate files"), ("job.view", "See background jobs"), ("job.manage", "Retry jobs and change schedules"),
    ("email.view", "Read connected mailboxes"), ("email.connect", "Connect a mailbox"),
    ("audit.view", "See the audit log"), ("privacy.manage", "Handle privacy requests, holds and erasure"), ("import.run", "Import records from files"),
];

pub fn catalogue() -> BTreeMap<String, String> {
    let mut all: BTreeMap<String, String> = BESPOKE.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect();
    for r in resources::all() {
        let plural = r.plural.to_lowercase();
        for (verb, text) in [("view", "See"), ("create", "Create"), ("update", "Change"), ("archive", "Archive"), ("export", "Export")] {
            all.entry(format!("{}.{verb}", r.permission)).or_insert_with(|| format!("{text} {plural}"));
        }
        for t in &r.transitions {
            if let Some(p) = t.permission { all.entry(p.into()).or_insert_with(|| format!("{} ({plural})", t.label)); }
        }
        for f in &r.fields {
            if let Some(p) = f.sensitive { all.entry(p.into()).or_insert_with(|| format!("See protected details of {plural}")); }
        }
    }
    all
}

pub struct RoleTemplate { pub name: &'static str, pub description: &'static str, pub scope: Scope, pub patterns: &'static [&'static str] }

/// Starting roles. Organizations can change them or add their own.
pub const ROLES: &[RoleTemplate] = &[
    RoleTemplate { name: "System Administrator", description: "Users, roles, settings and integrations. No access to money or passports.", scope: Scope::Org, patterns: &["dashboard.view", "user.*", "role.*", "branch.*", "department.*", "staff.view", "settings.*", "theme.manage", "integration.manage", "storage.manage", "job.*", "audit.view", "document_type.*", "checklist.*", "workflow.*", "page.*", "email_template.*", "incident.*"] },
    RoleTemplate { name: "Branch Manager", description: "Everything operational in one branch.", scope: Scope::Branch, patterns: &["dashboard.view", "candidate.*", "passport.*", "document.*", "employer.*", "employer_contract.*", "demand.*", "vacancy.*", "application.*", "interview.*", "scorecard.*", "medical.*", "training.*", "visa.*", "contract.*", "travel.*", "followup.*", "complaint.*", "task.*", "appointment.*", "communication.*", "staff.view", "attendance.*", "leave.*", "expense_claim.*", "ticket.*", "report.*", "accounting.view", "storage_location.*", "workflow.view", "vendor.view", "incident.*", "import.run"] },
    RoleTemplate { name: "HR Manager", description: "Staff records, attendance and leave.", scope: Scope::Org, patterns: &["dashboard.view", "staff.*", "attendance.*", "leave.*", "department.*", "branch.view", "task.*", "expense_claim.view"] },
    RoleTemplate { name: "Recruitment Officer", description: "Candidates, applications and interviews in one branch.", scope: Scope::Branch, patterns: &["dashboard.view", "candidate.view", "candidate.create", "candidate.update", "candidate.view_contact", "document.view", "document.upload", "document.download", "employer.view", "demand.view", "vacancy.view", "application.view", "application.create", "application.move", "interview.*", "scorecard.*", "training.*", "contract.view", "contract.create", "contract.update", "travel.view", "followup.*", "task.*", "appointment.*", "communication.*", "ticket.*", "workflow.view", "passport.view", "report.view"] },
    RoleTemplate { name: "Passport Custodian", description: "Receives, stores and dispatches passports in one branch.", scope: Scope::Branch, patterns: &["dashboard.view", "passport.view", "passport.create", "passport.update", "passport.view_sensitive_fields", "passport.move", "passport.checkout", "passport.dispatch", "passport.return", "passport.incident", "passport.inventory", "candidate.view", "document.view", "document.upload", "document.download", "storage_location.*", "task.*", "report.view"] },
    RoleTemplate { name: "Document Verifier", description: "Checks candidate documents and passports.", scope: Scope::Branch, patterns: &["dashboard.view", "candidate.view", "document.view", "document.upload", "document.download", "document.verify", "document.view_confidential", "passport.view", "passport.verify", "passport.view_sensitive_fields", "task.*"] },
    RoleTemplate { name: "Compliance Officer", description: "Demand approval, LT numbers, visas and complaints.", scope: Scope::Org, patterns: &["dashboard.view", "employer.*", "employer_contract.*", "demand.*", "vacancy.*", "candidate.view", "document.*", "application.view", "application.approve_move", "medical.*", "visa.*", "contract.*", "travel.*", "complaint.*", "incident.*", "followup.*", "report.*", "task.*", "checklist.*", "privacy.manage", "privacy_request.*", "consent.view", "workflow.view"] },
    RoleTemplate { name: "Accountant", description: "Prepares and posts accounts. Cannot approve vouchers they created.", scope: Scope::Org, patterns: &["dashboard.view", "accounting.*", "cost_centre.*", "budget.*", "exchange_rate.*", "tax_rate.*", "vendor.*", "expense_claim.*", "employer.view", "candidate.view", "staff.view", "document.view", "document.upload", "document.download", "report.*", "task.*"] },
    RoleTemplate { name: "Finance Manager", description: "Approves vouchers, closes periods and reads every financial report. Does not enter vouchers.", scope: Scope::Org, patterns: &["dashboard.view", "accounting.view", "accounting.export", "accounting.voucher.approve", "accounting.period.*", "accounting.rule.*", "expense_claim.view", "budget.*", "cost_centre.view", "vendor.view", "employer.view", "candidate.view", "staff.view", "document.view", "document.download", "report.*", "task.*"] },
    RoleTemplate { name: "Cashier", description: "Records receipts and payments in one branch.", scope: Scope::Branch, patterns: &["dashboard.view", "accounting.view", "accounting.settlement.create", "accounting.voucher.create", "candidate.view", "employer.view", "vendor.view", "document.view", "document.upload", "task.*"] },
    RoleTemplate { name: "Auditor", description: "Reads everything relevant to an audit and changes nothing.", scope: Scope::Org, patterns: &["dashboard.view", "audit.view", "accounting.view", "accounting.export", "report.*", "candidate.view", "passport.view", "document.view", "employer.view", "employer_contract.view", "demand.view", "vacancy.view", "application.view", "user.view", "role.view", "settings.view", "job.view"] },
    RoleTemplate { name: "Support Staff", description: "Own tasks, tickets and appointments.", scope: Scope::Own, patterns: &["dashboard.view", "task.*", "ticket.*", "appointment.*", "communication.*"] },
];

pub fn matches(pattern: &str, permission: &str) -> bool {
    match pattern.strip_suffix('*') { Some(prefix) => permission.starts_with(prefix), None => pattern == permission }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_role_pattern_matches_something() {
        let all = catalogue();
        for r in ROLES { for p in r.patterns { assert!(all.keys().any(|k| matches(p, k)), "{} uses {p}, which matches nothing", r.name); } }
    }
    #[test]
    fn every_kind_of_record_has_a_role_that_opens_it() {
        for d in crate::resources::all() { let p = format!("{}.view", d.permission); assert!(ROLES.iter().any(|r| r.patterns.iter().any(|x| matches(x, &p))), "only a super administrator could open {}", d.plural); }
    }
    #[test]
    fn duties_are_separated() {
        let has = |role: &str, p: &str| ROLES.iter().find(|r| r.name == role).unwrap().patterns.iter().any(|x| matches(x, p));
        assert!(!has("System Administrator", "accounting.voucher.post") && !has("System Administrator", "passport.dispatch"));
        assert!(!has("Cashier", "accounting.voucher.approve") && !has("Passport Custodian", "passport.approve_dispatch"));
        for p in catalogue().keys().filter(|p| !p.ends_with(".view") && !p.contains("export")) { assert!(!has("Auditor", p) || p == "dashboard.view", "auditor can {p}"); }
    }
}
