//! Commands that run outside the web server: migrations and the creation of an organization with the
//! records it cannot work without (roles, chart of accounts, document types, workflow, posting rules).
use crate::{config::Config, crypto, ctx::*, error::{Error, Result}};
use anyhow::{Context, bail};
use chrono::{NaiveDate, Utc};
use erp_domain::{calendar, permissions, workflow};
use uuid::Uuid;

pub async fn migrate(cfg: &Config) -> anyhow::Result<()> {
    let url = cfg.owner_url.as_deref().context("DATABASE_OWNER_URL is not set")?;
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1).connect(url).await?;
    sqlx::query("grant usage on schema public to erp_app, erp_system").execute(&pool).await.context("the roles erp_app and erp_system must exist")?;
    sqlx::migrate!("./migrations").run(&pool).await?;
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(include_str!("db/secure.sql")).execute(&mut *tx).await?;
    tx.commit().await?;
    seed_schedules(&pool).await?;
    pool.close().await;
    Ok(())
}

/// name, cron in Nepal time, description
pub const SCHEDULES: &[(&str, &str, &str)] = &[
    ("expiry_alerts", "0 7 * * *", "Passports, visas, medicals, documents and government approvals that expire soon"),
    ("overdue_alerts", "15 7 * * *", "Passports that should be back, overdue tasks and unpaid invoices"),
    ("stage_deadlines", "5 * * * *", "Applications that stayed in a stage longer than allowed"),
    ("appointment_reminders", "*/15 * * * *", "Interviews, appointments and departures in the next day"),
    ("mailbox_sync", "*/10 * * * *", "New messages of connected mailboxes"),
    ("ledger_check", "30 1 * * *", "Checks that every posted voucher balances and that invoices agree with their payments"),
    ("storage_check", "0 2 * * 0", "Reads a sample of stored files and compares their checksums"),
    ("cleanup", "30 2 * * *", "Removes expired sessions, tokens, exports and old job history"),
];
async fn seed_schedules(pool: &sqlx::PgPool) -> anyhow::Result<()> {
    for (name, cron, text) in SCHEDULES {
        sqlx::query("insert into schedules (name, cron, description, next_run_at) values ($1,$2,$3,$4) on conflict (name) do update set description = excluded.description").bind(name).bind(cron).bind(text).bind(crate::jobs::next_run(cron)?).execute(pool).await?;
    }
    Ok(())
}

/// event, debit account, credit account, narration. The side that is cash is replaced by the account on the form.
pub const POSTING_RULES: &[(&str, &str, &str, &str)] = &[
    ("sales_invoice", "1300", "4100", "Sales invoice"), ("purchase_invoice", "5900", "2100", "Purchase invoice"),
    ("receipt_invoice", "1210", "1300", "Receipt for invoices"), ("receipt_advance", "1210", "2120", "Advance received"),
    ("payment_invoice", "2100", "1210", "Payment of invoices"), ("payment_advance", "1310", "1210", "Advance paid"),
    ("expense_claim_approved", "5110", "2110", "Expense claim approved"), ("expense_claim_paid", "2110", "1210", "Expense claim paid"),
    ("fx_difference", "5950", "4900", "Exchange difference"),
];

type Account = (&'static str, &'static str, &'static str, &'static str, Option<&'static str>, bool, Option<&'static str>, &'static str);
/// code, name, Nepali name, class, parent, group, special use, cash flow. A starting point that an accountant should review.
const ACCOUNTS: &[Account] = &[
    ("1000", "Assets", "सम्पत्ति", "asset", None, true, None, "operating"),
    ("1110", "Cash in hand", "नगद मौज्दात", "asset", Some("1000"), false, Some("cash"), "operating"),
    ("1120", "Petty cash", "सानो नगद कोष", "asset", Some("1000"), false, Some("cash"), "operating"),
    ("1210", "Bank account", "बैंक खाता", "asset", Some("1000"), false, Some("bank"), "operating"),
    ("1300", "Accounts receivable", "असुल गर्नुपर्ने रकम", "asset", Some("1000"), false, Some("receivable"), "operating"),
    ("1310", "Advances paid", "पेश्की", "asset", Some("1000"), false, None, "operating"),
    ("1320", "Tax on purchases", "खरिदमा तिरेको कर", "asset", Some("1000"), false, None, "operating"),
    ("1330", "Tax withheld by customers", "अग्रिम कर कट्टी", "asset", Some("1000"), false, None, "operating"),
    ("1400", "Security deposits", "धरौटी", "asset", Some("1000"), false, None, "investing"),
    ("1510", "Furniture and equipment", "फर्निचर तथा उपकरण", "asset", Some("1000"), false, None, "investing"),
    ("1520", "Vehicles", "सवारी साधन", "asset", Some("1000"), false, None, "investing"),
    ("1590", "Accumulated depreciation", "सञ्चित ह्रास कट्टी", "asset", Some("1000"), false, None, "operating"),
    ("2000", "Liabilities", "दायित्व", "liability", None, true, None, "operating"),
    ("2100", "Accounts payable", "भुक्तानी दिनुपर्ने रकम", "liability", Some("2000"), false, Some("payable"), "operating"),
    ("2110", "Payable to staff", "कर्मचारीलाई दिनुपर्ने", "liability", Some("2000"), false, Some("payable"), "operating"),
    ("2120", "Advances received", "प्राप्त पेश्की", "liability", Some("2000"), false, None, "operating"),
    ("2200", "Tax on sales", "बिक्रीमा उठाएको कर", "liability", Some("2000"), false, None, "operating"),
    ("2210", "Withholding tax payable", "तिर्नुपर्ने कर कट्टी", "liability", Some("2000"), false, None, "operating"),
    ("2300", "Salaries payable", "तिर्नुपर्ने तलब", "liability", Some("2000"), false, None, "operating"),
    ("2500", "Loans", "ऋण", "liability", Some("2000"), false, None, "financing"),
    ("3000", "Equity", "पुँजी", "equity", None, true, None, "financing"),
    ("3100", "Share capital", "शेयर पुँजी", "equity", Some("3000"), false, None, "financing"),
    ("3200", "Retained earnings", "सञ्चित नाफा", "equity", Some("3000"), false, Some("retained_earnings"), "financing"),
    ("4000", "Income", "आम्दानी", "income", None, true, None, "operating"),
    ("4100", "Service fees from employers", "रोजगारदाताबाट सेवा शुल्क", "income", Some("4000"), false, None, "operating"),
    ("4200", "Service fees from candidates", "उम्मेदवारबाट सेवा शुल्क", "income", Some("4000"), false, None, "operating"),
    ("4300", "Other income", "अन्य आम्दानी", "income", Some("4000"), false, None, "operating"),
    ("4900", "Exchange gain", "विनिमय नाफा", "income", Some("4000"), false, None, "operating"),
    ("5000", "Expenses", "खर्च", "expense", None, true, None, "operating"),
    ("5100", "Salaries", "तलब", "expense", Some("5000"), false, None, "operating"),
    ("5110", "Staff expenses", "कर्मचारी खर्च", "expense", Some("5000"), false, None, "operating"),
    ("5200", "Rent", "भाडा", "expense", Some("5000"), false, None, "operating"),
    ("5210", "Utilities and internet", "बिजुली, पानी तथा इन्टरनेट", "expense", Some("5000"), false, None, "operating"),
    ("5300", "Medical checks", "स्वास्थ्य परीक्षण", "expense", Some("5000"), false, None, "operating"),
    ("5310", "Training and orientation", "तालिम तथा अभिमुखीकरण", "expense", Some("5000"), false, None, "operating"),
    ("5320", "Visa fees", "भिसा शुल्क", "expense", Some("5000"), false, None, "operating"),
    ("5330", "Air tickets", "हवाई टिकट", "expense", Some("5000"), false, None, "operating"),
    ("5340", "Advertising", "विज्ञापन", "expense", Some("5000"), false, None, "operating"),
    ("5350", "Government fees", "सरकारी दस्तुर", "expense", Some("5000"), false, None, "operating"),
    ("5400", "Office supplies", "कार्यालय सामग्री", "expense", Some("5000"), false, None, "operating"),
    ("5500", "Professional fees", "व्यावसायिक शुल्क", "expense", Some("5000"), false, None, "operating"),
    ("5600", "Bank charges", "बैंक शुल्क", "expense", Some("5000"), false, None, "operating"),
    ("5700", "Depreciation", "ह्रास कट्टी", "expense", Some("5000"), false, None, "operating"),
    ("5900", "Other expenses", "अन्य खर्च", "expense", Some("5000"), false, None, "operating"),
    ("5950", "Exchange loss", "विनिमय नोक्सान", "expense", Some("5000"), false, None, "operating"),
];

/// code, name, classification, has expiry, candidates may upload, image profile
const DOCUMENT_TYPES: &[(&str, &str, &str, bool, bool, &str)] = &[
    ("passport_scan", "Passport scan", "highly_confidential", true, true, "scan"), ("citizenship", "Citizenship certificate", "highly_confidential", false, true, "scan"), ("photo", "Photograph", "confidential", false, true, "web"),
    ("cv", "Curriculum vitae", "confidential", false, true, "scan"), ("education", "Education certificate", "confidential", false, true, "scan"), ("experience", "Experience letter", "confidential", false, true, "scan"), ("police_report", "Police report", "highly_confidential", true, true, "scan"),
    ("medical_report", "Medical report", "highly_confidential", true, false, "scan"), ("orientation_certificate", "Orientation certificate", "confidential", false, true, "scan"), ("visa_copy", "Visa", "confidential", true, false, "scan"), ("contract_signed", "Signed contract", "confidential", false, false, "scan"), ("ticket", "Air ticket", "confidential", false, false, "scan"), ("insurance", "Insurance policy", "confidential", true, false, "scan"),
    ("demand_letter", "Demand letter", "confidential", false, false, "scan"), ("power_of_attorney", "Power of attorney", "confidential", true, false, "scan"), ("employment_contract", "Sample employment contract", "confidential", false, false, "scan"), ("government_approval", "Government approval letter", "confidential", true, false, "scan"), ("employer_registration", "Employer registration", "confidential", true, false, "scan"), ("agency_agreement", "Service agreement", "confidential", true, false, "scan"),
    ("dispatch_proof", "Proof of dispatch", "confidential", false, false, "scan"), ("return_proof", "Proof of return", "confidential", false, false, "scan"), ("payment_proof", "Payment proof", "confidential", false, false, "scan"), ("bill", "Bill or receipt", "confidential", false, false, "scan"), ("other", "Other document", "confidential", false, true, "scan"),
];
const CHECKLISTS: &[(&str, &str, &[&str])] = &[
    ("Demand submission", "demands", &["demand_letter", "power_of_attorney", "employment_contract"]), ("Application", "applications", &["passport_scan", "photo"]), ("Visa", "visas", &["passport_scan", "photo", "medical_report"]),
    ("Deployment", "travels", &["visa_copy", "contract_signed", "ticket", "insurance", "orientation_certificate"]), ("Employer verification", "employers", &["employer_registration"]),
];
const PAGES: &[(&str, &str, &str, &str, &str)] = &[
    ("page", "about", "About us", "हाम्रो बारेमा", "Describe your company, its licence number and its offices here."), ("page", "privacy", "Privacy notice", "गोपनीयता सूचना", "Explain which personal data you collect, why, how long you keep it and how people can ask for a copy, a correction or erasure. Have this text checked by a lawyer before you publish it."),
    ("page", "terms", "Terms of use", "प्रयोगका सर्तहरू", "Describe the terms of your services. Have this text checked by a lawyer before you publish it."), ("page", "process", "How recruitment works", "भर्ना प्रक्रिया", "Describe the steps from application to departure, and every fee a candidate may be asked to pay."),
];

/// What the demo website says on the pages a real company writes for itself.
const DEMO_PAGES: [(&str, &str); 4] = [
    ("about", "Example Recruitment is a fictional company. It shows what this website looks like with content.\n\nOur head office is in Kathmandu and our second office is in Pokhara. We place people with employers in Qatar, the United Arab Emirates and Poland.\n\nA real company writes its licence number, its history and its offices here."),
    ("process", "1. **You register.** Online or at one of our offices. You need a passport and a photograph.\n2. **You apply for a job.** Every job here has an approved demand behind it.\n3. **We meet.** An interview with us or with the employer, in person or online.\n4. **You see a doctor.** The medical check shows whether the work suits your health.\n5. **You learn.** An orientation about the work, the law and daily life in the country.\n6. **We ask for the visa.** You can follow it in your account.\n7. **You read and sign the contract.** Compare it with the offer. Ask when something differs.\n8. **You fly.** Only when your visa, ticket, insurance and contract are all there.\n\n## What it costs\n\nApplying is free. Every later fee is shown to you in writing before you agree to it, and you get a receipt for every payment."),
    ("privacy", "This is the privacy notice of a fictional company.\n\nWe keep what we need to find you a job abroad: your details, your papers, your applications and your payments. Only people who work on your case can open them, and every look at your passport number is recorded.\n\nIn your account you can ask for a copy of your data, a correction or its deletion, and take back your consent.\n\nA real company has this text checked by a lawyer before it is published."),
    ("terms", "These are the terms of a fictional company, for demonstration only.\n\nApplying does not guarantee a job. The employer decides whom to hire. What counts is the contract that you sign.\n\nA real company has this text checked by a lawyer before it is published."),
];
pub struct NewOrg<'a> { pub slug: &'a str, pub name: &'a str, pub email: &'a str, pub admin: &'a str, pub password: Option<String> }
/// First day of the running Nepali fiscal year (1 Shrawan).
pub fn current_year_start(today: NaiveDate) -> Option<NaiveDate> {
    let b = calendar::to_bs(today)?;
    calendar::to_ad(calendar::BsDate { year: if b.month >= 4 { b.year } else { b.year - 1 }, month: 4, day: 1 })
}

/// Everything in one transaction: an organization either exists completely or not at all.
pub async fn create_org(app: &App, n: NewOrg<'_>) -> Result<(Uuid, Uuid)> {
    let org = Uuid::new_v4();
    let mut tx = app.sys.begin().await?;
    sqlx::query("insert into organizations (id, slug, name) values ($1,$2,$3)").bind(org).bind(n.slug).bind(n.name).execute(&mut *tx).await?;
    let branch: Uuid = sqlx::query_scalar("insert into branches (org_id, code, name, is_head_office) values ($1,'HO','Head office',true) returning id").bind(org).fetch_one(&mut *tx).await?;
    let user: Uuid = sqlx::query_scalar("insert into users (org_id, kind, email, name, status, is_super, branch_id, mfa_required) values ($1,'staff',$2,$3,$4,true,$5,true) returning id").bind(org).bind(n.email.trim().to_lowercase()).bind(n.admin).bind(if n.password.is_some() { "active" } else { "invited" }).bind(branch).fetch_one(&mut *tx).await?;
    if let Some(p) = n.password {
        if let Some(problem) = crypto::password_problem(&p, n.email) { return Err(Error::Bad(problem.into())); }
        sqlx::query("insert into credentials (user_id, password_hash) values ($1,$2)").bind(user).bind(crypto::hash_password(p).await?).execute(&mut *tx).await?;
    }
    let all = permissions::catalogue();
    for r in permissions::ROLES {
        let id: Uuid = sqlx::query_scalar("insert into roles (org_id, name, description, is_builtin, created_by) values ($1,$2,$3,true,$4) returning id").bind(org).bind(r.name).bind(r.description).bind(user).fetch_one(&mut *tx).await?;
        let list: Vec<&String> = all.keys().filter(|p| r.patterns.iter().any(|x| permissions::matches(x, p))).collect();
        sqlx::query("insert into role_permissions (role_id, org_id, permission, scope) select $1, $2, unnest($3::text[]), $4").bind(id).bind(org).bind(list).bind(serde_json::to_value(r.scope)?.as_str()).execute(&mut *tx).await?;
    }
    for (code, name, ne, class, parent, group, role, flow) in ACCOUNTS {
        sqlx::query("insert into accounts (org_id, code, name, name_ne, class, parent_id, is_group, role, cash_flow, created_by) values ($1,$2,$3,$4,$5,(select id from accounts where org_id = $1 and code = $6),$7,$8,$9,$10)").bind(org).bind(code).bind(name).bind(ne).bind(class).bind(parent).bind(group).bind(role).bind(flow).bind(user).execute(&mut *tx).await?;
    }
    for (event, d, c, text) in POSTING_RULES { sqlx::query("insert into posting_rules (org_id, event, version, debit_account, credit_account, narration, created_by) values ($1,$2,1,$3,$4,$5,$6)").bind(org).bind(event).bind(d).bind(c).bind(text).bind(user).execute(&mut *tx).await?; }
    // Inactive on purpose: a qualified accountant has to confirm the rate first.
    sqlx::query("insert into tax_rates (org_id, name, rate, output_account, input_account, is_active, created_by) values ($1,'VAT 13%',13,'2200','1320',false,$2)").bind(org).bind(user).execute(&mut *tx).await?;
    let start = current_year_start(Utc::now().date_naive()).ok_or_else(|| Error::Bad("The Nepali calendar does not cover today".into()))?;
    crate::accounting::insert_year(&mut tx, org, Some(user), start, true, "").await?;
    for (code, name, class, expiry, portal, profile) in DOCUMENT_TYPES { sqlx::query("insert into document_types (org_id, code, name, classification, has_expiry, portal_upload, image_profile, created_by) values ($1,$2,$3,$4,$5,$6,$7,$8)").bind(org).bind(code).bind(name).bind(class).bind(expiry).bind(portal).bind(profile).bind(user).execute(&mut *tx).await?; }
    for (name, subject, codes) in CHECKLISTS { sqlx::query("insert into checklists (org_id, name, subject, document_codes, created_by) values ($1,$2,$3,$4,$5)").bind(org).bind(name).bind(subject).bind(codes).bind(user).execute(&mut *tx).await?; }
    for (i, (kind, slug, title, ne, body)) in PAGES.iter().enumerate() { sqlx::query("insert into pages (org_id, kind, slug, title, title_ne, body, position, status, created_by) values ($1,$2,$3,$4,$8,$5,$6,'draft',$7)").bind(org).bind(kind).bind(slug).bind(title).bind(body).bind(i as i32).bind(user).bind(ne).execute(&mut *tx).await?; }
    let w: Uuid = sqlx::query_scalar("insert into workflows (org_id, name, is_default, created_by) values ($1,'Standard recruitment',true,$2) returning id").bind(org).bind(user).fetch_one(&mut *tx).await?;
    sqlx::query("insert into workflow_versions (org_id, workflow_id, version, status, graph, published_at, published_by, created_by) values ($1,$2,1,'published',$3,now(),$4,$4)").bind(org).bind(w).bind(serde_json::to_value(workflow::default_graph())?).bind(user).execute(&mut *tx).await?;
    sqlx::query("insert into storage_providers (org_id, name, kind, is_active, created_by, tested_at) values ($1,'Local disk','local',true,$2,now())").bind(org).bind(user).execute(&mut *tx).await?;
    sqlx::query("insert into audit_logs (org_id, actor_id, actor_name, action, resource, resource_id) values ($1,$2,'Command line','organization.create','organizations',$1)").bind(org).bind(user).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok((org, user))
}

/// `org-create <slug> <name> <admin email> <admin name>` prints a link where the administrator chooses a password.
pub async fn org_create(app: &App, args: &[String]) -> anyhow::Result<()> {
    let [slug, name, email, admin] = args else { bail!("usage: erp-api org-create <slug> <name> <administrator email> <administrator name>") };
    let (_, user) = create_org(app, NewOrg { slug, name, email, admin, password: None }).await.map_err(|e| anyhow::anyhow!("{e:?}"))?;
    let token = crate::auth::issue_token(app, user, "invite", 72).await.map_err(|e| anyhow::anyhow!("{e:?}"))?;
    println!("Created {name}. Open this link within 72 hours to choose the administrator password:\n{}/activate#{token}", app.cfg.public_url);
    Ok(())
}

/// Fictional records for local development. Refuses to run anywhere else.
pub async fn demo_seed(app: &App) -> anyhow::Result<()> {
    if app.cfg.production { bail!("demo-seed only runs in development"); }
    let password = crate::config::opt("DEMO_PASSWORD").filter(|p| p.len() >= 12).context("DEMO_PASSWORD is not set")?;
    let exists: bool = sqlx::query_scalar("select exists(select 1 from organizations where slug = $1)").bind(&app.cfg.public_org).fetch_one(&app.sys).await?;
    if exists { println!("The organization {} already exists. Nothing was changed.", app.cfg.public_org); return Ok(()); }
    let e = |e: Error| anyhow::anyhow!("{e:?}");
    let (org, owner) = create_org(app, NewOrg { slug: &app.cfg.public_org, name: "Example Recruitment (demo)", email: "admin@example.com", admin: "Demo Administrator", password: Some(password.clone()) }).await.map_err(e)?;
    let hash = crypto::hash_password(password).await?;
    let mut tx = app.tx(org).await.map_err(|x| anyhow::anyhow!("{x:?}"))?;
    sqlx::query("update organizations set name_ne = 'उदाहरण रिक्रुटमेन्ट (डेमो)' where id = $1").bind(org).execute(&mut *tx).await?;
    let ho: Uuid = sqlx::query_scalar("select id from branches where code = 'HO'").fetch_one(&mut *tx).await?;
    let pkr: Uuid = sqlx::query_scalar("insert into branches (org_id, code, name, address, created_by) values ($1,'PKR','Pokhara branch','Example Road, Pokhara',$2) returning id").bind(org).bind(owner).fetch_one(&mut *tx).await?;
    let mut users = Vec::new();
    for (mail, name, role, branch) in [("manager@example.com", "Demo Branch Manager", "Branch Manager", ho), ("recruiter@example.com", "Demo Recruiter", "Recruitment Officer", ho), ("custodian@example.com", "Demo Custodian", "Passport Custodian", ho), ("verifier@example.com", "Demo Verifier", "Document Verifier", ho), ("compliance@example.com", "Demo Compliance Officer", "Compliance Officer", ho), ("accountant@example.com", "Demo Accountant", "Accountant", ho), ("cashier@example.com", "Demo Cashier", "Cashier", ho), ("auditor@example.com", "Demo Auditor", "Auditor", ho), ("pokhara@example.com", "Demo Pokhara Recruiter", "Recruitment Officer", pkr)] {
        let staff: Uuid = sqlx::query_scalar("insert into staff (org_id, branch_id, number, status, full_name, position, email, joined_on, created_by) values ($1,$2,'STF-' || lpad((select count(*) + 1 from staff)::text, 6, '0'),'active',$3,$4,$5,current_date - 200,$6) returning id").bind(org).bind(branch).bind(name).bind(role).bind(mail).bind(owner).fetch_one(&mut *tx).await?;
        let u: Uuid = sqlx::query_scalar("insert into users (org_id, kind, email, name, status, branch_id, staff_id) values ($1,'staff',$2,$3,'active',$4,$5) returning id").bind(org).bind(mail).bind(name).bind(branch).bind(staff).fetch_one(&mut *tx).await?;
        sqlx::query("insert into user_roles (org_id, user_id, role_id, branch_id, granted_by) select $1, $2, id, case when $3 = any(array['Compliance Officer','Accountant','Auditor']) then null else $4::uuid end, $5 from roles where name = $3").bind(org).bind(u).bind(role).bind(branch).bind(owner).execute(&mut *tx).await?;
        users.push(u);
    }
    sqlx::query("insert into number_sequences (org_id, key, next) values ($1,'staff',10)").bind(org).execute(&mut *tx).await?;
    let room: Uuid = sqlx::query_scalar("insert into storage_locations (org_id, branch_id, number, status, kind, name, path, created_by) values ($1,$2,'LOC-000001','active','cabinet','Cabinet A','Cabinet A',$3) returning id").bind(org).bind(ho).bind(owner).fetch_one(&mut *tx).await?;
    for (i, d) in ["Drawer 1", "Drawer 2", "Drawer 3"].iter().enumerate() { sqlx::query("insert into storage_locations (org_id, branch_id, number, status, kind, name, path, parent_id, capacity, created_by) values ($1,$2,$3,'active','drawer',$4,'Cabinet A / ' || $4,$5,50,$6)").bind(org).bind(ho).bind(format!("LOC-{:06}", i + 2)).bind(d).bind(room).bind(owner).execute(&mut *tx).await?; }
    sqlx::query("insert into number_sequences (org_id, key, next) values ($1,'storage_locations',5)").bind(org).execute(&mut *tx).await?;
    for (slug, body) in DEMO_PAGES { sqlx::query("update pages set status = 'published', body = $3 where org_id = $1 and slug = $2").bind(org).bind(slug).bind(body).execute(&mut *tx).await?; }
    for (kind, slug, title, body) in [("service", "recruitment", "International recruitment", "We match candidates with verified employers abroad."), ("service", "orientation", "Pre-departure orientation", "Training about work, law and daily life in the destination country."), ("faq", "what-does-it-cost", "What does it cost to apply?", "Applying is free. Any later fee is shown in writing before you agree to it."), ("faq", "which-documents", "Which documents do I need?", "A valid passport and a photograph to start with. The portal shows what is missing."), ("notice", "office-hours", "Office hours", "Sunday to Friday, 10:00 to 17:00."), ("article", "before-you-sign", "Read this before you sign a contract", "Compare the contract with the offer: salary, working hours, holidays, accommodation and the length of the contract.")] { sqlx::query("insert into pages (org_id, kind, slug, title, body, status, created_by) values ($1,$2,$3,$4,$5,'published',$6)").bind(org).bind(kind).bind(slug).bind(title).bind(body).bind(owner).execute(&mut *tx).await?; }
    tx.commit().await?;
    for u in users { sqlx::query("insert into credentials (user_id, password_hash) values ($1,$2)").bind(u).bind(&hash).execute(&app.sys).await?; }
    println!("Created the demo organization. Sign in as admin@example.com, manager@example.com, recruiter@example.com, custodian@example.com, verifier@example.com, compliance@example.com, accountant@example.com, cashier@example.com, auditor@example.com or pokhara@example.com with DEMO_PASSWORD from .env.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Datelike;
    #[test]
    fn fiscal_year_start_is_first_shrawan() {
        assert_eq!(current_year_start("2024-07-16".parse().unwrap()).unwrap().to_string(), "2024-07-16");
        assert_eq!(current_year_start("2024-07-15".parse().unwrap()).unwrap().to_string(), "2023-07-17");
        assert!(current_year_start("2027-01-01".parse().unwrap()).unwrap().year() == 2026);
    }
    #[test]
    fn starting_data_is_consistent() {
        let acc = |c: &str| ACCOUNTS.iter().find(|a| a.0 == c);
        for (e, d, c, _) in POSTING_RULES { assert!(acc(d).is_some_and(|a| !a.5) && acc(c).is_some_and(|a| !a.5), "{e}"); }
        for (_, _, codes) in CHECKLISTS { for c in *codes { assert!(DOCUMENT_TYPES.iter().any(|t| t.0 == *c), "{c}"); } }
        for s in workflow::default_graph().stages { for c in s.required_documents { assert!(DOCUMENT_TYPES.iter().any(|t| t.0 == c)); } }
        for (name, cron, _) in SCHEDULES { assert!(crate::jobs::next_run(cron).is_ok(), "{name}"); }
    }
}
