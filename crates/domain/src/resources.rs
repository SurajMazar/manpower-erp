//! Record types that are mainly data plus a status. Each is declared once here; the API derives
//! validation, access checks, masking, transitions and documentation from it, and the web app its screens.
use crate::fields::{Field, Kind, Opt};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct State { pub key: &'static str, pub label: &'static str, pub tone: &'static str }

#[derive(Debug, Clone, Serialize)]
pub struct Move { pub from: &'static str, pub to: &'static str, pub label: &'static str, pub permission: Option<&'static str>, pub reason: bool }

#[derive(Debug, Clone, Serialize)]
pub struct Resource {
    /// URL segment and table name.
    pub name: &'static str,
    pub label: &'static str,
    pub plural: &'static str,
    pub permission: &'static str,
    pub group: &'static str,
    pub title: &'static str,
    /// Prefix of the automatic number, when the record has one.
    pub number: Option<&'static str>,
    pub fields: Vec<Field>,
    pub states: Vec<State>,
    pub transitions: Vec<Move>,
    /// Created and changed only by their own module, never by the generic endpoints.
    pub managed: bool,
    /// Shown in the navigation.
    pub nav: bool,
}

impl Resource {
    pub fn field(&self, name: &str) -> Option<&Field> { self.fields.iter().find(|f| f.name == name) }
    fn number(mut self, p: &'static str) -> Self { self.number = Some(p); self }
    fn managed(mut self) -> Self { self.managed = true; self }
    fn hidden(mut self) -> Self { self.nav = false; self }
    fn states(mut self, s: &[(&'static str, &'static str, &'static str)]) -> Self { self.states = s.iter().map(|(key, label, tone)| State { key, label, tone }).collect(); self }
    fn go(mut self, from: &[&'static str], to: &'static str, label: &'static str) -> Self { for f in from { self.transitions.push(Move { from: f, to, label, permission: None, reason: false }); } self }
    fn guarded(mut self, from: &[&'static str], to: &'static str, label: &'static str, p: &'static str) -> Self { for f in from { self.transitions.push(Move { from: f, to, label, permission: Some(p), reason: false }); } self }
    fn because(mut self, from: &[&'static str], to: &'static str, label: &'static str, p: Option<&'static str>) -> Self { for f in from { self.transitions.push(Move { from: f, to, label, permission: p, reason: true }); } self }
}

fn res(name: &'static str, label: &'static str, plural: &'static str, permission: &'static str, group: &'static str, title: &'static str, fields: Vec<Field>) -> Resource {
    Resource { name, label, plural, permission, group, title, number: None, fields, states: vec![], transitions: vec![], managed: false, nav: true }
}
fn t(n: &'static str, l: &'static str) -> Field { Field::new(n, l, Kind::Text) }
fn long(n: &'static str, l: &'static str) -> Field { Field::new(n, l, Kind::LongText) }
fn int(n: &'static str, l: &'static str) -> Field { Field::new(n, l, Kind::Int).range(0, 1_000_000) }
fn money(n: &'static str, l: &'static str) -> Field { Field::new(n, l, Kind::Money) }
fn date(n: &'static str, l: &'static str) -> Field { Field::new(n, l, Kind::Date) }
fn time(n: &'static str, l: &'static str) -> Field { Field::new(n, l, Kind::DateTime) }
fn yes(n: &'static str, l: &'static str) -> Field { Field::new(n, l, Kind::Bool).default("false") }
fn tags(n: &'static str, l: &'static str) -> Field { Field::new(n, l, Kind::Tags) }
fn link(n: &'static str, l: &'static str, to: &'static str) -> Field { let mut f = Field::new(n, l, Kind::Ref); f.reference = Some(to); f }
fn pick(n: &'static str, l: &'static str, o: &[(&'static str, &'static str)]) -> Field { let mut f = Field::new(n, l, Kind::Enum); f.options = o.iter().map(|(value, label)| Opt { value, label }).collect(); f }
fn country(n: &'static str, l: &'static str) -> Field { Field::new(n, l, Kind::Country) }
fn currency() -> Field { Field::new("currency", "Currency", Kind::Currency) }
fn phone(n: &'static str, l: &'static str) -> Field { Field::new(n, l, Kind::Phone) }
fn email() -> Field { Field::new("email", "Email", Kind::Email) }

const PROVIDED: &[(&str, &str)] = &[("provided", "Provided by employer"), ("allowance", "Allowance paid"), ("not_provided", "Not provided")];
const PRIORITY: &[(&str, &str)] = &[("low", "Low"), ("normal", "Normal"), ("high", "High"), ("urgent", "Urgent")];
const LEVELS: &[(&str, &str)] = &[("none", "No formal education"), ("primary", "Primary"), ("slc", "SEE / SLC"), ("plus2", "+2"), ("bachelor", "Bachelor"), ("master", "Master or higher")];
const SUBJECTS: &[(&str, &str)] = &[("candidates", "Candidate"), ("employers", "Employer"), ("demands", "Demand"), ("applications", "Application"), ("passports", "Passport")];

fn subject() -> Vec<Field> { vec![pick("subject_type", "About", SUBJECTS).filter().fixed(), Field::new("subject_id", "Record", Kind::Ref).filter().fixed()] }
fn with(mut a: Vec<Field>, b: Vec<Field>) -> Vec<Field> { a.extend(b); a }

pub fn find(name: &str) -> Option<Resource> { all().into_iter().find(|r| r.name == name) }

pub fn all() -> Vec<Resource> {
    vec![
        // People
        res("candidates", "Candidate", "Candidates", "candidate", "Recruitment", "full_name", vec![
            t("full_name", "Full name").req().list().search().help("As printed in the passport"), t("name_ne", "Name in Nepali").search(), date("date_of_birth", "Date of birth").req(),
            pick("gender", "Gender", &[("male", "Male"), ("female", "Female"), ("other", "Other")]).req().filter(),
            phone("phone", "Phone").req().list().search().secret("candidate.view_contact").section("Contact"), email().search().secret("candidate.view_contact").section("Contact"),
            t("address", "Permanent address").secret("candidate.view_contact").section("Contact"), t("district", "District").filter().list().section("Contact"), t("province", "Province").section("Contact"),
            t("emergency_name", "Emergency contact").secret("candidate.view_contact").section("Contact"), phone("emergency_phone", "Emergency phone").secret("candidate.view_contact").section("Contact"),
            t("citizenship_no", "Citizenship number").secret("candidate.view_identity").encrypted().section("Identity"),
            pick("education", "Education", LEVELS).section("Work"),
            int("experience_years", "Experience in years").range(0, 60).section("Work"), tags("skills", "Skills").section("Work"), tags("languages", "Languages").section("Work"), tags("preferred_countries", "Preferred countries").section("Work"),
            pick("source", "Source", &[("walk_in", "Walk-in"), ("website", "Website"), ("referral", "Referral"), ("agent", "Agent"), ("campaign", "Campaign")]).list().filter().default("walk_in").section("Work"), long("notes", "Internal notes").section("Work"),
        ]).number("CAN").states(&[("registered", "Registered", "info"), ("active", "Active", "ok"), ("placed", "Placed", "ok"), ("inactive", "Inactive", "muted"), ("blacklisted", "Blacklisted", "danger")])
            .go(&["registered", "inactive"], "active", "Activate").go(&["active"], "placed", "Mark as placed").go(&["placed"], "active", "Return to active").go(&["registered", "active", "placed"], "inactive", "Deactivate")
            .because(&["registered", "active", "inactive"], "blacklisted", "Blacklist", Some("candidate.blacklist")).because(&["blacklisted"], "active", "Remove from blacklist", Some("candidate.blacklist")),
        res("candidate_education", "School", "Education", "candidate", "Recruitment", "institution", vec![
            link("candidate_id", "Candidate", "candidates").req().list().filter().fixed(), pick("level", "Level", LEVELS).req().list(), t("institution", "School or college").req().list().search(), t("field_of_study", "Subject").list(), int("completed_year", "Year completed").range(1940, 2100).list().help("In the Gregorian calendar (AD)"), t("result", "Result").list(),
        ]).hidden(),
        res("candidate_experience", "Job", "Work history", "candidate", "Recruitment", "position", vec![
            link("candidate_id", "Candidate", "candidates").req().list().filter().fixed(), t("position", "Position").req().list().search(), t("employer", "Employer").req().list(), country("country", "Country").list(), date("started_on", "From").req().list(), date("ended_on", "Until").list().help("Leave empty when it still goes on"), long("duties", "Duties"),
        ]).hidden(),
        // Employers and demand
        res("employers", "Employer", "Employers", "employer", "Employers", "name", vec![
            t("name", "Company name").req().list().search(), country("country", "Country").req().list().filter(), t("registration_no", "Registration number").search(), t("industry", "Industry").list().filter(), t("address", "Address"), phone("phone", "Phone"), email(), Field::new("website", "Website", Kind::Url),
            currency().default("USD").section("Commercial terms"), money("service_fee", "Service fee per worker").section("Commercial terms"), int("payment_days", "Payment terms in days").range(0, 365).section("Commercial terms"), long("terms", "Commercial terms").section("Commercial terms"), long("notes", "Internal notes"),
        ]).number("EMP").states(&[("prospect", "Prospect", "info"), ("under_verification", "Under verification", "warn"), ("verified", "Verified", "ok"), ("suspended", "Suspended", "danger")])
            .go(&["prospect", "suspended"], "under_verification", "Start verification").guarded(&["under_verification"], "verified", "Verify employer", "employer.verify").because(&["under_verification"], "prospect", "Return to prospect", Some("employer.verify")).because(&["verified", "under_verification"], "suspended", "Suspend", Some("employer.verify")),
        res("employer_contacts", "Contact person", "Contact persons", "employer", "Employers", "name", vec![link("employer_id", "Employer", "employers").req().list().filter().fixed(), t("name", "Name").req().list().search(), t("position", "Position").list(), phone("phone", "Phone").list(), email().list(), yes("is_primary", "Main contact").list()]).hidden(),
        res("employer_contracts", "Service agreement", "Service agreements", "employer_contract", "Employers", "title", vec![link("employer_id", "Employer", "employers").req().list().filter().fixed(), t("title", "Title").req().list().search(), date("starts_on", "Starts").req().list(), date("ends_on", "Ends").list(), long("terms", "Terms")]).number("AGR")
            .states(&[("draft", "Draft", "muted"), ("active", "Active", "ok"), ("ended", "Ended", "muted")]).go(&["draft"], "active", "Activate").because(&["active"], "ended", "End agreement", None),
        res("demands", "Demand", "Demands", "demand", "Employers", "job_title", vec![
            link("employer_id", "Employer", "employers").req().list().filter().fixed(), country("country", "Country").req().list().filter(), t("job_title", "Job title").req().list().search(), t("category", "Job category").filter(), long("description", "Job description"),
            int("workers", "Workers required").req().range(1, 100_000).list(), int("approved_workers", "Workers approved").system().list(), date("apply_by", "Application deadline"),
            money("salary", "Monthly salary").req().section("Terms"), currency().req().section("Terms"), Field::new("hours_per_day", "Hours per day", Kind::Decimal).range(1, 24).section("Terms"), int("days_per_week", "Days per week").range(1, 7).section("Terms"), int("contract_months", "Contract length in months").req().range(1, 120).section("Terms"),
            pick("accommodation", "Accommodation", PROVIDED).section("Terms"), pick("food", "Food", PROVIDED).section("Terms"), pick("transport", "Transport", PROVIDED).section("Terms"), long("benefits", "Other benefits").section("Terms"),
            pick("gender", "Gender eligibility", &[("any", "Any"), ("male", "Male"), ("female", "Female")]).default("any").section("Eligibility").help("Restrict only where the destination's law allows it"), int("min_age", "Minimum age").range(18, 70).section("Eligibility"), int("max_age", "Maximum age").range(18, 70).section("Eligibility"), t("education", "Education").section("Eligibility"), int("experience_years", "Experience in years").range(0, 40).section("Eligibility"), tags("skills", "Skills").section("Eligibility"),
        ]).number("DEM").states(&[("draft", "Draft", "muted"), ("internal_review", "Internal review", "info"), ("awaiting_documents", "Awaiting documents", "warn"), ("ready", "Ready for submission", "info"), ("submitted", "Submitted", "info"), ("correction_required", "Correction required", "warn"), ("approved", "Approved", "ok"), ("published", "Published", "ok"), ("recruiting", "Recruiting", "ok"), ("filled", "Filled", "ok"), ("closed", "Closed", "muted"), ("rejected", "Rejected", "danger"), ("cancelled", "Cancelled", "muted"), ("expired", "Expired", "danger")])
            .go(&["draft"], "internal_review", "Send for internal review").because(&["internal_review"], "draft", "Return to draft", Some("demand.approve_internal")).guarded(&["internal_review"], "awaiting_documents", "Approve internally", "demand.approve_internal").go(&["awaiting_documents"], "ready", "Documents complete")
            .go(&["published"], "recruiting", "Start recruiting").go(&["recruiting"], "filled", "Mark as filled").go(&["filled"], "recruiting", "Reopen recruiting").go(&["approved", "published", "recruiting", "filled"], "closed", "Close demand")
            .because(&["draft", "internal_review", "awaiting_documents", "ready", "correction_required"], "cancelled", "Cancel demand", None),
        res("vacancies", "Vacancy", "Vacancies", "vacancy", "Employers", "title", vec![
            link("demand_id", "Demand", "demands").req().list().filter().fixed(), t("title", "Public title").req().list().search(), t("title_ne", "Title in Nepali"), t("category", "Category").req().list().filter(), int("openings", "Openings").req().range(1, 100_000).list(), date("apply_by", "Application deadline").req().list(), long("description", "Description").req(), long("requirements", "Requirements"),
            t("slug", "Web address").system(), time("published_at", "Published at").system(),
        ]).number("VAC").states(&[("draft", "Draft", "muted"), ("published", "Published", "ok"), ("closed", "Closed", "muted")]).guarded(&["draft", "closed"], "published", "Publish vacancy", "vacancy.publish").guarded(&["published"], "closed", "Close vacancy", "vacancy.publish"),
        // Recruitment records
        res("interviews", "Interview", "Interviews", "interview", "Recruitment", "round_name", vec![
            link("application_id", "Application", "applications").req().list().filter().fixed(), t("round_name", "Round").req().list().default("First round"), time("starts_at", "Starts").req().list(), pick("mode", "Mode", &[("in_person", "In person"), ("online", "Online"), ("phone", "Phone")]).req().list().default("in_person"), t("location", "Location"), Field::new("meeting_url", "Meeting link", Kind::Url), tags("panel", "Interview panel"),
            pick("result", "Result", &[("pass", "Pass"), ("fail", "Fail"), ("hold", "On hold")]).list().filter(), t("result_reason", "Reason for the result"),
        ]).number("INT").states(&[("scheduled", "Scheduled", "info"), ("completed", "Completed", "ok"), ("no_show", "No-show", "danger"), ("cancelled", "Cancelled", "muted")]).go(&["scheduled"], "completed", "Complete interview").go(&["scheduled"], "no_show", "Record no-show").because(&["scheduled"], "cancelled", "Cancel interview", None),
        res("scorecards", "Scorecard", "Scorecards", "scorecard", "Recruitment", "recommendation", vec![
            link("interview_id", "Interview", "interviews").req().list().filter().fixed(), Field::new("scores", "Scores", Kind::Scores).req().help("1 is poor, 5 is excellent"), pick("recommendation", "Recommendation", &[("select", "Select"), ("hold", "Hold"), ("reject", "Reject")]).req().list(), long("notes", "Confidential notes").secret("scorecard.view_notes"),
        ]).hidden(),
        res("medicals", "Medical check", "Medical checks", "medical", "Processing", "provider", vec![
            link("application_id", "Application", "applications").req().list().filter().fixed(), t("provider", "Medical provider").req().list().search(), time("appointment_at", "Appointment").list(), date("result_on", "Result date"), date("expires_on", "Valid until").list(), t("certificate_no", "Certificate number").secret("medical.view_details"), long("remarks", "Medical remarks").secret("medical.view_details"), yes("is_retest", "Retest"),
        ]).number("MED").states(&[("scheduled", "Scheduled", "info"), ("pending", "Result pending", "warn"), ("fit", "Fit", "ok"), ("unfit", "Unfit", "danger"), ("expired", "Expired", "danger")]).go(&["scheduled"], "pending", "Examination done").guarded(&["pending"], "fit", "Record fit", "medical.record_result").because(&["pending"], "unfit", "Record unfit", Some("medical.record_result")).go(&["fit"], "expired", "Mark as expired"),
        res("trainings", "Training", "Training", "training", "Processing", "course", vec![
            link("application_id", "Application", "applications").req().list().filter().fixed(), t("course", "Course").req().list().search().default("Pre-departure orientation"), t("provider", "Provider").req().list(), date("starts_on", "Starts").req().list(), date("ends_on", "Ends"), int("attendance", "Attendance in percent").range(0, 100), t("certificate_no", "Certificate number"),
        ]).number("TRN").states(&[("scheduled", "Scheduled", "info"), ("attending", "Attending", "info"), ("completed", "Completed", "ok"), ("failed", "Failed", "danger"), ("cancelled", "Cancelled", "muted")]).go(&["scheduled"], "attending", "Start training").go(&["attending"], "completed", "Complete training").because(&["attending"], "failed", "Record as failed", None).because(&["scheduled", "attending"], "cancelled", "Cancel training", None),
        res("visas", "Visa", "Visas", "visa", "Processing", "category", vec![
            link("application_id", "Application", "applications").req().list().filter().fixed(), country("country", "Destination").req().list().filter(), t("category", "Visa category").req().list(), t("centre", "Embassy or visa centre").list(), date("submitted_on", "Submitted"), time("appointment_at", "Appointment"), t("reference_no", "Reference number").search().list(), t("visa_no", "Visa number").secret("visa.view_details").encrypted(), date("issued_on", "Issued"), date("expires_on", "Expires").list(), yes("passport_sent", "Passport sent with application"), t("remarks", "Remarks"),
        ]).number("VIS").states(&[("preparing", "Preparing", "muted"), ("submitted", "Submitted", "info"), ("processing", "Processing", "info"), ("approved", "Approved", "ok"), ("rejected", "Rejected", "danger"), ("expired", "Expired", "danger"), ("cancelled", "Cancelled", "muted")]).go(&["preparing"], "submitted", "Mark as submitted").go(&["submitted"], "processing", "Mark as processing").guarded(&["submitted", "processing"], "approved", "Record approval", "visa.record_result").because(&["submitted", "processing"], "rejected", "Record rejection", Some("visa.record_result")).go(&["approved"], "expired", "Mark as expired").because(&["preparing", "submitted"], "cancelled", "Cancel visa", None),
        res("contracts", "Contract", "Contracts", "contract", "Processing", "kind", vec![
            link("application_id", "Application", "applications").req().list().filter().fixed(), pick("kind", "Type", &[("offer", "Offer"), ("employment", "Employment contract")]).req().list().filter().fixed(), int("revision", "Revision").system().list(), money("salary", "Monthly salary").req().list(), currency().req().list(), Field::new("hours_per_day", "Hours per day", Kind::Decimal).range(1, 24), int("days_per_week", "Days per week").range(1, 7), int("contract_months", "Length in months").req().range(1, 120), pick("accommodation", "Accommodation", PROVIDED), pick("food", "Food", PROVIDED), pick("transport", "Transport", PROVIDED), long("benefits", "Other benefits"), date("signed_on", "Signed on"),
        ]).number("CON").states(&[("draft", "Draft", "muted"), ("sent", "Sent for signature", "info"), ("signed", "Signed", "ok"), ("superseded", "Superseded", "muted"), ("cancelled", "Cancelled", "muted")]).go(&["draft"], "sent", "Send for signature").guarded(&["sent"], "signed", "Record signature", "contract.record_signature").because(&["draft", "sent"], "cancelled", "Cancel contract", None).because(&["signed"], "superseded", "Supersede", Some("contract.record_signature")),
        res("travels", "Travel", "Travel and deployment", "travel", "Processing", "flight_no", vec![
            link("application_id", "Application", "applications").req().list().filter().fixed(), t("airline", "Airline").req().list(), t("flight_no", "Flight number").req().list().search(), t("ticket_no", "Ticket number").secret("travel.view_details"), t("booking_ref", "Booking reference").secret("travel.view_details"), time("departs_at", "Departs").req().list(), t("from_airport", "From").req().default("KTM").list(), t("to_airport", "To").req().list(), time("arrives_at", "Arrives"), money("fare", "Fare"), currency().default("NPR"),
        ]).number("TRV").states(&[("planned", "Planned", "muted"), ("booked", "Booked", "info"), ("departed", "Departed", "ok"), ("arrived", "Arrived", "ok"), ("no_show", "No-show", "danger"), ("cancelled", "Cancelled", "muted")]).go(&["planned"], "booked", "Confirm booking").guarded(&["booked"], "departed", "Confirm departure", "travel.confirm_departure").go(&["departed"], "arrived", "Confirm arrival").because(&["booked"], "no_show", "Record no-show", None).because(&["planned", "booked"], "cancelled", "Cancel travel", None),
        // Welfare
        res("followups", "Follow-up", "Follow-ups", "followup", "Welfare", "topic", vec![link("candidate_id", "Candidate", "candidates").req().list().filter().fixed(), t("topic", "Topic").req().list().search(), date("due_on", "Due").req().list(), pick("party", "Spoke with", &[("candidate", "Candidate"), ("employer", "Employer"), ("family", "Family")]).default("candidate"), long("outcome", "Outcome")]).number("FUP")
            .states(&[("open", "Open", "info"), ("done", "Done", "ok")]).go(&["open"], "done", "Complete follow-up").go(&["done"], "open", "Reopen"),
        res("complaints", "Complaint", "Complaints", "complaint", "Welfare", "category", vec![
            link("candidate_id", "Candidate", "candidates").req().list().filter().fixed(), pick("category", "Category", &[("salary", "Salary"), ("contract_mismatch", "Contract mismatch"), ("safety", "Safety"), ("accommodation", "Accommodation"), ("abuse", "Abuse"), ("repatriation", "Return or repatriation"), ("other", "Other")]).req().list().filter(), pick("severity", "Severity", PRIORITY).req().list().filter().default("normal"), long("description", "Description").req().secret("complaint.view_details"), long("resolution", "Resolution").secret("complaint.view_details"), yes("replacement_needed", "Replacement needed"),
        ]).number("CMP").states(&[("open", "Open", "warn"), ("investigating", "Investigating", "info"), ("resolved", "Resolved", "ok"), ("closed", "Closed", "muted")]).go(&["open"], "investigating", "Start investigation").because(&["investigating"], "resolved", "Resolve complaint", Some("complaint.resolve")).go(&["resolved"], "closed", "Close complaint").because(&["resolved", "closed"], "investigating", "Reopen", None),
        // Office
        res("tasks", "Task", "Tasks", "task", "Office", "title", with(vec![t("title", "Title").req().list().search(), long("details", "Details"), date("due_on", "Due").list(), pick("priority", "Priority", PRIORITY).default("normal").list().filter()], subject()))
            .states(&[("open", "Open", "info"), ("in_progress", "In progress", "warn"), ("done", "Done", "ok"), ("cancelled", "Cancelled", "muted")]).go(&["open"], "in_progress", "Start task").go(&["open", "in_progress"], "done", "Complete task").go(&["open", "in_progress"], "cancelled", "Cancel task").go(&["done", "cancelled"], "open", "Reopen"),
        res("appointments", "Appointment", "Appointments", "appointment", "Office", "title", vec![t("title", "Title").req().list().search(), link("candidate_id", "Candidate", "candidates").list().filter(), time("starts_at", "Starts").req().list(), t("location", "Location").list(), long("details", "Details"), yes("visible_to_candidate", "Show in the candidate portal")])
            .states(&[("scheduled", "Scheduled", "info"), ("done", "Done", "ok"), ("cancelled", "Cancelled", "muted")]).go(&["scheduled"], "done", "Mark as done").go(&["scheduled"], "cancelled", "Cancel appointment"),
        res("communications", "Conversation", "Conversations", "communication", "Office", "summary", with(vec![pick("channel", "Channel", &[("phone", "Phone"), ("email", "Email"), ("sms", "SMS"), ("whatsapp", "WhatsApp"), ("meeting", "Meeting"), ("letter", "Letter")]).req().list().filter(), pick("direction", "Direction", &[("incoming", "Incoming"), ("outgoing", "Outgoing")]).req().list(), time("happened_at", "When").req().list(), long("summary", "Summary").req().list().search()], subject())),
        res("tickets", "Support request", "Support requests", "ticket", "Office", "subject", vec![t("subject", "Subject").req().list().search(), link("candidate_id", "Candidate", "candidates").list().filter(), t("contact_name", "Name"), t("contact", "Email or phone").secret("ticket.view_contact"), long("body", "Message").req(), long("reply", "Reply to candidate"), pick("priority", "Priority", PRIORITY).default("normal").list().filter()]).number("TKT")
            .states(&[("open", "Open", "warn"), ("answered", "Answered", "ok"), ("closed", "Closed", "muted")]).go(&["open"], "answered", "Mark as answered").go(&["open", "answered"], "closed", "Close request").go(&["answered", "closed"], "open", "Reopen"),
        res("incidents", "Incident", "Incidents", "incident", "Office", "title", vec![t("title", "Title").req().list().search(), pick("kind", "Type", &[("data_breach", "Data breach"), ("account", "Compromised account"), ("passport", "Passport"), ("finance", "Finance"), ("system", "System"), ("other", "Other")]).req().list().filter(), pick("severity", "Severity", PRIORITY).req().list().default("normal"), time("detected_at", "Detected").req(), long("details", "What happened").req(), long("containment", "Containment"), long("review", "Review and lessons")]).number("INC")
            .states(&[("open", "Open", "danger"), ("contained", "Contained", "warn"), ("resolved", "Resolved", "ok"), ("reviewed", "Reviewed", "muted")]).go(&["open"], "contained", "Mark as contained").go(&["open", "contained"], "resolved", "Resolve incident").go(&["resolved"], "reviewed", "Complete review"),
        // Staff
        res("staff", "Staff member", "Staff", "staff", "Staff", "full_name", vec![t("full_name", "Full name").req().list().search(), t("position", "Position").req().list(), link("department_id", "Department", "departments").filter(), phone("phone", "Phone").secret("staff.view_private"), email().list(), date("joined_on", "Joined"), date("left_on", "Left"), money("basic_salary", "Basic salary").secret("staff.view_salary"), t("pan_no", "PAN").secret("staff.view_private").encrypted()]).number("STF")
            .states(&[("active", "Active", "ok"), ("left", "Left", "muted")]).go(&["active"], "left", "Record departure").go(&["left"], "active", "Reinstate"),
        res("attendance", "Attendance entry", "Attendance", "attendance", "Staff", "day", vec![link("staff_id", "Staff member", "staff").req().list().filter().fixed(), date("day", "Day").req().list().filter().fixed(), pick("kind", "Attendance", &[("present", "Present"), ("half_day", "Half day"), ("remote", "Remote"), ("absent", "Absent"), ("holiday", "Holiday")]).req().list().filter(), time("check_in", "Check in"), time("check_out", "Check out"), t("remarks", "Remarks")]),
        res("leaves", "Leave request", "Leave", "leave", "Staff", "kind", vec![link("staff_id", "Staff member", "staff").req().list().filter().fixed(), pick("kind", "Leave type", &[("annual", "Annual"), ("sick", "Sick"), ("festival", "Festival"), ("maternity", "Maternity or paternity"), ("unpaid", "Unpaid"), ("other", "Other")]).req().list().filter(), date("starts_on", "From").req().list(), date("ends_on", "To").req().list(), long("reason", "Reason")]).number("LEV")
            .states(&[("requested", "Requested", "warn"), ("approved", "Approved", "ok"), ("rejected", "Rejected", "danger"), ("cancelled", "Cancelled", "muted")]).guarded(&["requested"], "approved", "Approve leave", "leave.approve").because(&["requested"], "rejected", "Reject leave", Some("leave.approve")).go(&["requested", "approved"], "cancelled", "Cancel leave"),
        // Finance master data
        res("vendors", "Vendor", "Vendors", "vendor", "Finance", "name", vec![t("name", "Name").req().list().search(), pick("kind", "Type", &[("travel", "Travel agency"), ("medical", "Medical centre"), ("training", "Training centre"), ("courier", "Courier"), ("supplier", "Supplier"), ("other", "Other")]).req().list().filter(), t("pan_no", "PAN or VAT number").search(), phone("phone", "Phone").list(), email(), t("address", "Address"), long("notes", "Notes")]).number("VEN")
            .states(&[("active", "Active", "ok"), ("inactive", "Inactive", "muted")]).go(&["active"], "inactive", "Deactivate").go(&["inactive"], "active", "Activate"),
        res("expense_claims", "Expense claim", "Expense claims", "expense_claim", "Finance", "title", vec![t("title", "Title").req().list().search(), link("staff_id", "Staff member", "staff").req().list().filter().fixed(), money("amount", "Amount").req().list(), date("spent_on", "Spent on").req().list(), t("category", "Category").list(), long("details", "Details")]).number("EXP")
            .states(&[("draft", "Draft", "muted"), ("submitted", "Submitted", "warn"), ("approved", "Approved", "ok"), ("paid", "Paid", "ok"), ("rejected", "Rejected", "danger")]).go(&["draft"], "submitted", "Submit claim").guarded(&["submitted"], "approved", "Approve claim", "expense_claim.approve").because(&["submitted"], "rejected", "Reject claim", Some("expense_claim.approve")),
        res("cost_centres", "Cost centre", "Cost centres", "cost_centre", "Finance", "name", vec![t("code", "Code").req().list().search(), t("name", "Name").req().list().search()]),
        res("exchange_rates", "Exchange rate", "Exchange rates", "exchange_rate", "Finance", "currency", vec![currency().req().list().filter().fixed(), date("day", "Day").req().list().fixed(), Field::new("rate", "Rate in base currency for 1 unit", Kind::Decimal).req().list(), t("source", "Source").list()]),
        res("tax_rates", "Tax rate", "Tax rates", "tax_rate", "Finance", "name", vec![t("name", "Name").req().list(), Field::new("rate", "Percent", Kind::Decimal).req().range(0, 100).list(), t("output_account", "Account code for sales tax").req(), t("input_account", "Account code for purchase tax").req(), yes("is_active", "In use").list()]),
        res("budgets", "Budget", "Budgets", "budget", "Finance", "account_code", vec![t("account_code", "Account code").req().list().search(), date("starts_on", "From").req().list(), date("ends_on", "To").req().list(), money("amount", "Amount").req().list(), link("cost_centre_id", "Cost centre", "cost_centres").filter()]),
        // Website
        res("pages", "Page", "Website content", "page", "Website", "title", vec![pick("kind", "Type", &[("page", "Page"), ("notice", "Notice"), ("article", "Article"), ("faq", "FAQ"), ("service", "Service")]).req().list().filter(), t("slug", "Web address").req().list().search().help("Lowercase letters, digits and hyphens"), t("title", "Title").req().list().search(), t("title_ne", "Title in Nepali"), long("body", "Text").req().help("Markdown"), long("body_ne", "Text in Nepali"), t("seo_description", "Search engine description"), int("position", "Order").default("0")])
            .states(&[("draft", "Draft", "muted"), ("published", "Published", "ok"), ("archived", "Archived", "muted")]).guarded(&["draft", "archived"], "published", "Publish page", "page.publish").guarded(&["published"], "archived", "Take page offline", "page.publish"),
        // Privacy
        res("consents", "Consent", "Consents", "consent", "Administration", "notice_version", vec![link("candidate_id", "Candidate", "candidates").list().filter(), t("purpose", "Purpose").list(), t("notice_version", "Notice version").list(), time("given_at", "Given").list(), time("withdrawn_at", "Withdrawn").list()]).managed(),
        res("privacy_requests", "Privacy request", "Privacy requests", "privacy_request", "Administration", "kind", vec![link("candidate_id", "Candidate", "candidates").req().list().filter().fixed(), pick("kind", "Request", &[("access", "Copy of data"), ("correction", "Correction"), ("erasure", "Erasure")]).req().list().filter(), long("details", "Details"), long("outcome", "Outcome")]).number("PRV")
            .states(&[("open", "Open", "warn"), ("in_progress", "In progress", "info"), ("completed", "Completed", "ok"), ("refused", "Refused", "danger")]).go(&["open"], "in_progress", "Start").guarded(&["in_progress"], "completed", "Complete request", "privacy.manage").because(&["open", "in_progress"], "refused", "Refuse request", Some("privacy.manage")),
        // Organization set-up
        res("branches", "Branch", "Branches", "branch", "Administration", "name", vec![t("code", "Code").req().list().search(), t("name", "Name").req().list().search(), t("address", "Address").list(), phone("phone", "Phone"), yes("is_head_office", "Head office").list()]),
        res("departments", "Department", "Departments", "department", "Administration", "name", vec![t("name", "Name").req().list().search(), t("code", "Code").req().list()]),
        res("storage_locations", "Storage location", "Storage locations", "storage_location", "Passports", "path", vec![link("parent_id", "Inside", "storage_locations").fixed(), pick("kind", "Type", &[("room", "Room"), ("cabinet", "Cabinet"), ("drawer", "Drawer"), ("shelf", "Shelf"), ("locker", "Locker"), ("folder", "Folder")]).req().list().filter(), t("name", "Name").req().list().search().fixed(), t("path", "Full location").system().list(), int("capacity", "Capacity")]).number("LOC"),
        res("document_types", "Document type", "Document types", "document_type", "Administration", "name", vec![t("code", "Code").req().list().search().fixed(), t("name", "Name").req().list().search(), pick("classification", "Classification", &[("internal", "Internal"), ("confidential", "Confidential"), ("highly_confidential", "Highly confidential")]).req().list().default("confidential"), yes("has_expiry", "Has an expiry date").list(), yes("portal_upload", "Candidates may upload it").list(), pick("image_profile", "Image optimization", &[("scan", "Document scan (keeps small text readable)"), ("web", "Web photo")]).req().default("scan")]),
        res("checklists", "Checklist", "Checklists", "checklist", "Administration", "name", vec![t("name", "Name").req().list().search(), pick("subject", "Used for", &[("demands", "Demand submission"), ("applications", "Application"), ("visas", "Visa"), ("travels", "Deployment"), ("employers", "Employer verification")]).req().list().filter(), country("country", "Country").list().filter().help("Leave empty for every country"), tags("document_codes", "Required document type codes").req()]),
        res("email_templates", "Email template", "Email templates", "email_template", "Administration", "event", vec![t("event", "Event").req().list().search().fixed(), pick("language", "Language", &[("en", "English"), ("ne", "Nepali")]).req().list().default("en").fixed(), t("subject", "Subject").req().list(), long("body", "Text").req().help("Use {{name}}, {{reference}} and {{link}}")]),
    ]
}

/// Countries offered in pickers: ISO 3166 code and English name.
pub const COUNTRIES: &[(&str, &str)] = &[("NP", "Nepal"), ("AE", "United Arab Emirates"), ("BH", "Bahrain"), ("CY", "Cyprus"), ("HR", "Croatia"), ("IN", "India"), ("IL", "Israel"), ("JP", "Japan"), ("JO", "Jordan"), ("KR", "South Korea"), ("KW", "Kuwait"), ("MV", "Maldives"), ("MY", "Malaysia"), ("MT", "Malta"), ("OM", "Oman"), ("PL", "Poland"), ("PT", "Portugal"), ("QA", "Qatar"), ("RO", "Romania"), ("SA", "Saudi Arabia"), ("RS", "Serbia"), ("SG", "Singapore"), ("TR", "Türkiye"), ("GB", "United Kingdom")];
pub const CURRENCIES: &[&str] = &["NPR", "USD", "AED", "BHD", "EUR", "GBP", "ILS", "INR", "JOD", "JPY", "KRW", "KWD", "MVR", "MYR", "OMR", "PLN", "QAR", "RON", "SAR", "SGD", "TRY"];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    #[test]
    fn definitions_are_consistent() {
        let all = all();
        let names: HashSet<_> = all.iter().map(|r| r.name).collect();
        assert_eq!(names.len(), all.len());
        for r in &all {
            assert!(r.field(r.title).is_some(), "{} has no title field {}", r.name, r.title);
            let keys: HashSet<_> = r.states.iter().map(|s| s.key).collect();
            for m in &r.transitions { assert!(keys.contains(m.from) && keys.contains(m.to), "{}: {} → {}", r.name, m.from, m.to); }
            let unique: HashSet<_> = r.fields.iter().map(|f| f.name).collect();
            assert_eq!(unique.len(), r.fields.len(), "{} repeats a field", r.name);
            for f in &r.fields {
                if let Some(to) = f.reference { assert!(names.contains(to) || to == "applications", "{}.{} → {to}", r.name, f.name); }
                assert!(!f.encrypted || (f.sensitive.is_some() && !f.search && !f.filter), "{}.{}: encrypted fields must be protected and cannot be searched", r.name, f.name);
            }
        }
    }
    #[test]
    fn government_steps_are_not_plain_transitions() {
        let d = find("demands").unwrap();
        for to in ["submitted", "correction_required", "approved", "published", "rejected", "expired"] { assert!(!d.transitions.iter().any(|m| m.to == to), "{to} needs evidence and belongs to the approvals module"); }
    }
}
