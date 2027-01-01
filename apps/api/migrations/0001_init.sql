-- Shared shape of every business record. Tables copy it with LIKE, which also copies defaults and indexes.
create table organizations (
  id uuid primary key default gen_random_uuid(), slug text not null unique check (slug ~ '^[a-z0-9-]{2,40}$'),
  name text not null, name_ne text, currency text not null default 'NPR', country text not null default 'NP', timezone text not null default 'Asia/Kathmandu',
  created_at timestamptz not null default now()
);
create table _base (
  id uuid primary key default gen_random_uuid(), org_id uuid not null, branch_id uuid, department_id uuid, number text,
  status text, assigned_to uuid, created_by uuid, created_at timestamptz not null default now(), updated_at timestamptz not null default now(),
  archived_at timestamptz, version int not null default 1, unique (org_id, number)
);
create index on _base (org_id, created_at desc);
create index on _base (org_id, branch_id);

create table branches (like _base including all, code text not null, name text not null, address text, phone text, is_head_office bool not null default false, unique (org_id, code));
create table departments (like _base including all, code text not null, name text not null, unique (org_id, code));
create table staff (like _base including all, full_name text not null, position text not null, phone text, email text, joined_on date, left_on date, basic_salary numeric(20,4), pan_no text);
alter table _base add foreign key (org_id) references organizations(id);

-- Accounts and access
create table users (
  id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), kind text not null check (kind in ('staff','candidate')),
  email text not null check (email = lower(email)), name text not null, status text not null default 'invited' check (status in ('invited','active','suspended')),
  is_super bool not null default false, branch_id uuid references branches(id), department_id uuid references departments(id), staff_id uuid references staff(id),
  locale text not null default 'en' check (locale in ('en','ne')), mfa_required bool not null default false, prefs jsonb not null default '{}', last_login_at timestamptz,
  created_by uuid, created_at timestamptz not null default now(), updated_at timestamptz not null default now(), unique (email), check (kind = 'staff' or not is_super)
);
create table credentials (user_id uuid primary key references users(id) on delete cascade, password_hash text not null, changed_at timestamptz not null default now());
create table sessions (
  id uuid primary key default gen_random_uuid(), user_id uuid not null references users(id) on delete cascade, token_hash bytea not null unique, created_at timestamptz not null default now(),
  last_seen_at timestamptz not null default now(), expires_at timestamptz not null, revoked_at timestamptz, ip text, user_agent text, mfa_at timestamptz, step_up_at timestamptz
);
create index on sessions (user_id) where revoked_at is null;
create table auth_challenges (
  id uuid primary key default gen_random_uuid(), user_id uuid references users(id) on delete cascade, kind text not null, token_hash bytea not null unique, code_hash bytea, data jsonb not null default '{}',
  attempts int not null default 0, expires_at timestamptz not null, used_at timestamptz, created_at timestamptz not null default now()
);
create table auth_tokens (
  id uuid primary key default gen_random_uuid(), user_id uuid not null references users(id) on delete cascade, purpose text not null check (purpose in ('invite','reset','verify_email')),
  token_hash bytea not null unique, expires_at timestamptz not null, used_at timestamptz, created_at timestamptz not null default now()
);
create table mfa_totp (user_id uuid primary key references users(id) on delete cascade, secret_enc text not null, confirmed_at timestamptz, last_step bigint not null default 0);
create table recovery_codes (id uuid primary key default gen_random_uuid(), user_id uuid not null references users(id) on delete cascade, code_hash bytea not null, used_at timestamptz);
create table identities (id uuid primary key default gen_random_uuid(), user_id uuid not null references users(id) on delete cascade, issuer text not null, subject text not null, email text, created_at timestamptz not null default now(), unique (issuer, subject));
create table login_events (id bigint generated always as identity primary key, user_id uuid references users(id) on delete cascade, email_hash bytea, ok bool not null, reason text, ip text, user_agent text, at timestamptz not null default now());
create index on login_events (user_id, at desc);

create table roles (id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), name text not null, description text, parent_id uuid references roles(id), is_builtin bool not null default false, created_by uuid, created_at timestamptz not null default now(), updated_at timestamptz not null default now(), archived_at timestamptz, unique (org_id, name), check (parent_id <> id));
create table role_permissions (role_id uuid not null references roles(id) on delete cascade, org_id uuid not null references organizations(id), permission text not null, scope text not null check (scope in ('own','assigned','department','branch','org')), primary key (role_id, permission));
create table user_roles (id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), user_id uuid not null references users(id) on delete cascade, role_id uuid not null references roles(id), branch_id uuid references branches(id), department_id uuid references departments(id), starts_at timestamptz not null default now(), expires_at timestamptz, granted_by uuid, created_at timestamptz not null default now(), unique nulls not distinct (user_id, role_id, branch_id));
create table user_permissions (id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), user_id uuid not null references users(id) on delete cascade, permission text not null, scope text not null check (scope in ('own','assigned','department','branch','org')), branch_id uuid references branches(id), expires_at timestamptz not null, reason text not null, granted_by uuid, created_at timestamptz not null default now());

-- Platform
create table settings (org_id uuid not null references organizations(id), key text not null, value jsonb not null, updated_by uuid, updated_at timestamptz not null default now(), primary key (org_id, key));
create table secrets (org_id uuid not null references organizations(id), key text not null, value_enc text not null, updated_by uuid, updated_at timestamptz not null default now(), primary key (org_id, key));
create table themes (id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), name text not null, tokens jsonb not null, status text not null default 'draft' check (status in ('draft','published','previous')), published_at timestamptz, created_by uuid, created_at timestamptz not null default now(), updated_at timestamptz not null default now());
create unique index one_published_theme on themes (org_id) where status = 'published';
create table saved_views (id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), user_id uuid not null references users(id) on delete cascade, resource text not null, name text not null, query jsonb not null, is_shared bool not null default false, created_at timestamptz not null default now(), unique (user_id, resource, name));
create table number_sequences (org_id uuid not null references organizations(id), key text not null, next bigint not null default 1, primary key (org_id, key));
create table approvals (id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), subject_type text not null, subject_id uuid not null, action text not null, decision text not null check (decision in ('approved','rejected')), reason text, user_id uuid not null references users(id), at timestamptz not null default now(), unique (subject_type, subject_id, action, user_id));
create table audit_logs (id uuid primary key default gen_random_uuid(), seq bigint generated always as identity, org_id uuid references organizations(id), actor_id uuid, actor_name text, action text not null, resource text, resource_id uuid, result text not null default 'ok' check (result in ('ok','denied','failed')), request_id text, ip text, details jsonb not null default '{}', at timestamptz not null default now());
create index on audit_logs (org_id, at desc);
create index on audit_logs (org_id, resource, resource_id, at desc);
create table idempotency_keys (org_id uuid not null references organizations(id), user_id uuid not null, key text not null, fingerprint bytea not null, response jsonb not null, created_at timestamptz not null default now(), primary key (org_id, user_id, key));
create table jobs (id uuid primary key default gen_random_uuid(), org_id uuid references organizations(id), kind text not null, payload jsonb not null default '{}', status text not null default 'queued' check (status in ('queued','running','done','failed','dead')), attempts int not null default 0, max_attempts int not null default 5, dedupe_key text unique, run_at timestamptz not null default now(), started_at timestamptz, heartbeat_at timestamptz, finished_at timestamptz, duration_ms int, error text, created_at timestamptz not null default now());
create index on jobs (run_at) where status in ('queued','failed');
create index on jobs (org_id, created_at desc);
create table schedules (name text primary key, cron text not null, enabled bool not null default true, last_run_at timestamptz, next_run_at timestamptz not null default now(), description text not null);
create table notifications (id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), user_id uuid not null references users(id) on delete cascade, category text not null, title text not null, body text, link text, event_key text not null, read_at timestamptz, created_at timestamptz not null default now(), unique (user_id, event_key));
create index on notifications (user_id, created_at desc);
create table outgoing_emails (id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), event text not null, recipient text not null, subject text not null, status text not null default 'queued', error text, sent_at timestamptz, created_at timestamptz not null default now());
create table exports (id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), user_id uuid not null references users(id) on delete cascade, report text not null, format text not null check (format in ('csv','xlsx','pdf')), params jsonb not null, status text not null default 'queued', storage_key text, file_name text, rows int, error text, created_at timestamptz not null default now(), expires_at timestamptz);

-- Candidates
create table candidates (like _base including all, full_name text not null, name_ne text, date_of_birth date not null, gender text not null, phone text, email text, address text, district text, province text, emergency_name text, emergency_phone text, citizenship_no text, education text, experience_years int, skills text[], languages text[], preferred_countries text[], source text default 'walk_in', notes text, user_id uuid unique references users(id), legal_hold text, erased_at timestamptz);
create index on candidates (org_id, lower(full_name));
create index on candidates (org_id, phone);
create table consents (like _base including all, candidate_id uuid references candidates(id), user_id uuid references users(id), purpose text not null, notice_version text not null, given_at timestamptz not null default now(), withdrawn_at timestamptz);

-- Files
create table storage_providers (id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), name text not null, kind text not null check (kind in ('local','s3','gcs')), config jsonb not null default '{}', is_active bool not null default false, created_by uuid, created_at timestamptz not null default now(), tested_at timestamptz);
create unique index one_active_provider on storage_providers (org_id) where is_active;
create table document_types (like _base including all, code text not null, name text not null, classification text not null default 'confidential', has_expiry bool not null default false, portal_upload bool not null default false, image_profile text not null default 'scan', unique (org_id, code));
create table documents (
  id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), branch_id uuid references branches(id), type_id uuid not null references document_types(id),
  owner_type text not null, owner_id uuid not null, title text not null, tags text[] not null default '{}', classification text not null, status text not null default 'pending' check (status in ('pending','verified','rejected')), status_reason text, verified_by uuid, verified_at timestamptz,
  expires_on date, current_version int not null default 1, created_by uuid, created_at timestamptz not null default now(), updated_at timestamptz not null default now(), archived_at timestamptz
);
create index on documents (org_id, owner_type, owner_id);
create index on documents (org_id, expires_on) where archived_at is null;
create table document_versions (
  id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), document_id uuid not null references documents(id), version int not null, provider_id uuid not null references storage_providers(id), storage_key text not null unique,
  file_name text not null, mime text not null, size bigint not null, sha256 bytea not null, original_size bigint not null, original_mime text not null, original_sha256 bytea not null, width int, height int, optimized bool not null default false, original_key text,
  scan_status text not null check (scan_status in ('quarantined','clean','infected','erased')), scan_detail text, erased_at timestamptz, uploaded_by uuid, created_at timestamptz not null default now(), unique (document_id, version)
);
create index on document_versions (org_id, original_sha256);
create table storage_migrations (id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), source_id uuid not null references storage_providers(id), target_id uuid not null references storage_providers(id), status text not null default 'queued' check (status in ('queued','copying','verified','switched','rolled_back','failed')), total int not null default 0, copied int not null default 0, failed int not null default 0, bytes bigint not null default 0, report jsonb not null default '{}', created_by uuid, created_at timestamptz not null default now(), finished_at timestamptz, switched_at timestamptz, check (source_id <> target_id));

-- Passports and physical custody
create table storage_locations (like _base including all, parent_id uuid references storage_locations(id), kind text not null, name text not null, path text not null, capacity int);
create unique index on storage_locations (org_id, branch_id, path);
create table passports (
  like _base including all, candidate_id uuid not null references candidates(id), number_enc text not null, number_hash bytea not null, number_last text not null, holder_name text not null, issuing_country text not null, issued_on date not null, expires_on date not null, passport_type text not null default 'ordinary' check (passport_type in ('ordinary','official','diplomatic','emergency')), place_of_issue text, notes text, verified_by uuid, verified_at timestamptz, status_reason text,
  custody_state text check (custody_state in ('virtual','in_office','checked_out','dispatched','with_candidate','lost')), custody_seq int not null default 0, custody_at timestamptz, location_id uuid references storage_locations(id), custody_recipient text, custody_branch_id uuid references branches(id),
  constraint passport_number_unique unique (org_id, number_hash), check (expires_on > issued_on)
);
create index on passports (org_id, candidate_id);
create index on passports (org_id, custody_state);
create table custody_events (
  id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), passport_id uuid not null references passports(id), seq int not null, kind text not null, from_state text, to_state text not null, from_location_id uuid references storage_locations(id), location_id uuid references storage_locations(id), branch_id uuid references branches(id),
  recipient text, recipient_org text, source text, condition text, reason text, notes text, reference text, evidence uuid[] not null default '{}', corrects_id uuid references custody_events(id), actor_id uuid not null references users(id), occurred_at timestamptz not null default now(), created_at timestamptz not null default now(), unique (passport_id, seq)
);
create table passport_dispatches (
  like _base including all, passport_id uuid not null references passports(id), recipient_kind text not null check (recipient_kind in ('embassy','employer','agent','candidate','branch','other')), recipient text not null, recipient_org text, to_branch_id uuid references branches(id), method text not null check (method in ('courier','hand','post','staff')), destination text not null, tracking_no text, dispatched_on date not null, expected_return_on date, notes text, proof uuid[] not null, reason text not null,
  sent_event_id uuid references custody_events(id), return_event_id uuid references custody_events(id), acknowledged_at timestamptz, acknowledged_by text
);
create unique index one_open_dispatch on passport_dispatches (passport_id) where status in ('awaiting_approval','sent');
create table inventory_checks (like _base including all, location_id uuid references storage_locations(id), finished_at timestamptz, result jsonb);
create table inventory_scans (check_id uuid not null references inventory_checks(id), org_id uuid not null references organizations(id), passport_id uuid references passports(id), code text not null, scanned_by uuid, at timestamptz not null default now(), primary key (check_id, code));

-- Employers, demands, approvals
create table employers (like _base including all, name text not null, country text not null, registration_no text, industry text, address text, phone text, email text, website text, currency text default 'USD', service_fee numeric(20,4), payment_days int, terms text, notes text);
create table employer_contacts (like _base including all, employer_id uuid not null references employers(id), name text not null, position text, phone text, email text, is_primary bool not null default false);
create table employer_contracts (like _base including all, employer_id uuid not null references employers(id), title text not null, starts_on date not null, ends_on date, terms text);
create table demands (like _base including all, employer_id uuid not null references employers(id), country text not null, job_title text not null, category text, description text, workers int not null check (workers > 0), approved_workers int check (approved_workers > 0), apply_by date, salary numeric(20,4) not null, currency text not null, hours_per_day numeric(5,2), days_per_week int, contract_months int not null, accommodation text, food text, transport text, benefits text, gender text default 'any', min_age int, max_age int, education text, experience_years int, skills text[], check (min_age is null or max_age is null or min_age <= max_age));
create table demand_approvals (
  id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), demand_id uuid not null references demands(id), status text not null default 'submitted' check (status in ('submitted','correction_required','approved','rejected')), office text not null, issuing_authority text not null, submitted_on date not null, submitted_by uuid not null, acknowledgement_no text, correction_note text,
  lt_number text, approved_on date, valid_until date, approved_workers int check (approved_workers > 0), evidence uuid[] not null default '{}', created_at timestamptz not null default now(), updated_at timestamptz not null default now(),
  constraint lt_number_unique unique (org_id, issuing_authority, lt_number), check (status <> 'approved' or (lt_number is not null and approved_on is not null and valid_until is not null and approved_workers is not null and cardinality(evidence) > 0))
);
create unique index one_open_approval on demand_approvals (demand_id) where status in ('submitted','correction_required','approved');
create table vacancies (like _base including all, demand_id uuid not null references demands(id), title text not null, title_ne text, category text not null, openings int not null check (openings > 0), apply_by date not null, description text not null, requirements text, slug text not null, published_at timestamptz, unique (org_id, slug));

-- Recruitment
create table workflows (id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), name text not null, country text, branch_id uuid references branches(id), is_default bool not null default false, created_by uuid, created_at timestamptz not null default now(), archived_at timestamptz, unique (org_id, name));
create unique index one_default_workflow on workflows (org_id) where is_default;
create table workflow_versions (id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), workflow_id uuid not null references workflows(id), version int not null, status text not null default 'draft' check (status in ('draft','published','retired')), graph jsonb not null, published_at timestamptz, published_by uuid, created_by uuid, created_at timestamptz not null default now(), unique (workflow_id, version));
create unique index one_draft_version on workflow_versions (workflow_id) where status = 'draft';
create unique index one_published_version on workflow_versions (workflow_id) where status = 'published';
create table applications (like _base including all, candidate_id uuid not null references candidates(id), vacancy_id uuid not null references vacancies(id), demand_id uuid not null references demands(id), workflow_version_id uuid not null references workflow_versions(id), stage text not null, stage_kind text not null, stage_since timestamptz not null default now(), stage_due_at timestamptz, source text not null default 'staff', cover_note text, outcome_reason text);
create unique index one_live_application on applications (candidate_id, vacancy_id) where stage_kind not in ('rejected','withdrawn');
create index on applications (org_id, demand_id, stage_kind);
create table application_events (id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), application_id uuid not null references applications(id), from_stage text, to_stage text not null, from_version_id uuid references workflow_versions(id), version_id uuid not null references workflow_versions(id), reason text, actor_id uuid, at timestamptz not null default now());
create table move_requests (id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), application_id uuid not null references applications(id), from_stage text not null, to_stage text not null, reason text, status text not null default 'pending' check (status in ('pending','approved','rejected')), requested_by uuid not null, decided_by uuid, decided_at timestamptz, created_at timestamptz not null default now());
create unique index one_pending_move on move_requests (application_id) where status = 'pending';
create table interviews (like _base including all, application_id uuid not null references applications(id), round_name text not null default 'First round', starts_at timestamptz not null, mode text not null default 'in_person', location text, meeting_url text, panel text[], result text, result_reason text);
create table scorecards (like _base including all, interview_id uuid not null references interviews(id), scores jsonb not null, recommendation text not null, notes text, unique (interview_id, created_by));
create table medicals (like _base including all, application_id uuid not null references applications(id), provider text not null, appointment_at timestamptz, result_on date, expires_on date, certificate_no text, remarks text, is_retest bool not null default false);
create table trainings (like _base including all, application_id uuid not null references applications(id), course text not null default 'Pre-departure orientation', provider text not null, starts_on date not null, ends_on date, attendance int, certificate_no text);
create table visas (like _base including all, application_id uuid not null references applications(id), country text not null, category text not null, centre text, submitted_on date, appointment_at timestamptz, reference_no text, visa_no text, issued_on date, expires_on date, passport_sent bool not null default false, remarks text);
create table contracts (like _base including all, application_id uuid not null references applications(id), kind text not null, revision int not null default 1, salary numeric(20,4) not null, currency text not null, hours_per_day numeric(5,2), days_per_week int, contract_months int not null, accommodation text, food text, transport text, benefits text, signed_on date, unique (application_id, kind, revision));
create table travels (like _base including all, application_id uuid not null references applications(id), airline text not null, flight_no text not null, ticket_no text, booking_ref text, departs_at timestamptz not null, from_airport text not null default 'KTM', to_airport text not null, arrives_at timestamptz, fare numeric(20,4), currency text default 'NPR');
create unique index one_live_travel on travels (application_id) where status in ('planned','booked','departed','arrived');
create table followups (like _base including all, candidate_id uuid not null references candidates(id), topic text not null, due_on date not null, party text default 'candidate', outcome text);
create table complaints (like _base including all, candidate_id uuid not null references candidates(id), category text not null, severity text not null default 'normal', description text not null, resolution text, replacement_needed bool not null default false);
create table tasks (like _base including all, title text not null, details text, due_on date, priority text default 'normal', subject_type text, subject_id uuid);
create index on tasks (org_id, assigned_to, status);
create table appointments (like _base including all, title text not null, candidate_id uuid references candidates(id), starts_at timestamptz not null, location text, details text, visible_to_candidate bool not null default false);
create table communications (like _base including all, channel text not null, direction text not null, happened_at timestamptz not null, summary text not null, subject_type text, subject_id uuid);
create table tickets (like _base including all, subject text not null, candidate_id uuid references candidates(id), contact_name text, contact text, body text not null, reply text, priority text default 'normal');
create table incidents (like _base including all, title text not null, kind text not null, severity text not null default 'normal', detected_at timestamptz not null, details text not null, containment text, review text);
create table attendance (like _base including all, staff_id uuid not null references staff(id), day date not null, kind text not null, check_in timestamptz, check_out timestamptz, remarks text, unique (staff_id, day));
create table leaves (like _base including all, staff_id uuid not null references staff(id), kind text not null, starts_on date not null, ends_on date not null, reason text, check (ends_on >= starts_on));
create table pages (like _base including all, kind text not null, slug text not null check (slug ~ '^[a-z0-9]+(-[a-z0-9]+)*$'), title text not null, title_ne text, body text not null, body_ne text, seo_description text, position int default 0, unique (org_id, slug));
create table privacy_requests (like _base including all, candidate_id uuid not null references candidates(id), kind text not null, details text, outcome text);
create table checklists (like _base including all, name text not null, subject text not null, country text, document_codes text[] not null);
create table email_templates (like _base including all, event text not null, language text not null default 'en', subject text not null, body text not null, unique (org_id, event, language));
create table mailboxes (id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), user_id uuid not null references users(id) on delete cascade, address text not null, token_enc text not null, history_id text, status text not null default 'connected', error text, synced_at timestamptz, created_at timestamptz not null default now(), unique (user_id, address));
create table email_messages (id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), mailbox_id uuid not null references mailboxes(id) on delete cascade, remote_id text not null, thread_id text not null, from_address text, to_address text, subject text, snippet text, labels text[] not null default '{}', has_attachments bool not null default false, sent_at timestamptz, subject_type text, subject_id uuid, unique (mailbox_id, remote_id));

-- Accounting
create table vendors (like _base including all, name text not null, kind text not null, pan_no text, phone text, email text, address text, notes text);
create table expense_claims (like _base including all, title text not null, staff_id uuid not null references staff(id), amount numeric(20,4) not null check (amount > 0), spent_on date not null, category text, details text, voucher_id uuid);
create table cost_centres (like _base including all, code text not null, name text not null, unique (org_id, code));
create table exchange_rates (like _base including all, currency text not null, day date not null, rate numeric(20,8) not null check (rate > 0), source text, unique (org_id, currency, day));
create table tax_rates (like _base including all, name text not null, rate numeric(9,4) not null, output_account text not null, input_account text not null, is_active bool not null default true, unique (org_id, name));
create table fiscal_years (id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), name text not null, starts_on date not null, ends_on date not null, calendar text not null check (calendar in ('bs','ad')), status text not null default 'open' check (status in ('open','closed')), closing_voucher_id uuid, created_by uuid, created_at timestamptz not null default now(), closed_at timestamptz, unique (org_id, name), check (ends_on > starts_on));
create extension if not exists btree_gist;
alter table fiscal_years add constraint fiscal_years_do_not_overlap exclude using gist (org_id with =, daterange(starts_on, ends_on, '[]') with &&);
create table periods (id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), fiscal_year_id uuid not null references fiscal_years(id), name text not null, starts_on date not null, ends_on date not null, locked_at timestamptz, locked_by uuid);
alter table periods add constraint periods_do_not_overlap exclude using gist (org_id with =, daterange(starts_on, ends_on, '[]') with &&);
create table accounts (
  id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), code text not null, name text not null, name_ne text, class text not null check (class in ('asset','liability','equity','income','expense')), parent_id uuid references accounts(id), is_group bool not null default false,
  role text check (role in ('cash','bank','receivable','payable','retained_earnings')), currency text, cash_flow text not null default 'operating' check (cash_flow in ('operating','investing','financing')), is_active bool not null default true, created_by uuid, created_at timestamptz not null default now(), updated_at timestamptz not null default now(), unique (org_id, code)
);
create table vouchers (
  id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), branch_id uuid references branches(id), department_id uuid references departments(id), assigned_to uuid references users(id), fiscal_year_id uuid references fiscal_years(id), type text not null check (type in ('journal','payment','receipt','contra','sales','purchase','credit_note','debit_note','adjustment','opening','closing')), number text, date date not null, narration text not null, reference text,
  status text not null default 'draft' check (status in ('draft','submitted','approved','posted','cancelled')), total numeric(20,4) not null default 0, source_type text, source_id uuid, posting_rule_id uuid, reverses_id uuid references vouchers(id), reversed_by_id uuid references vouchers(id), reverse_reason text,
  created_by uuid not null, submitted_at timestamptz, approved_at timestamptz, posted_by uuid, posted_at timestamptz, created_at timestamptz not null default now(), updated_at timestamptz not null default now(), version int not null default 1, unique (org_id, fiscal_year_id, number), check (status <> 'posted' or (number is not null and fiscal_year_id is not null))
);
create unique index one_posting_per_source on vouchers (org_id, source_type, source_id) where source_type is not null and reverses_id is null and status <> 'cancelled';
create unique index one_reversal on vouchers (reverses_id) where reverses_id is not null;
create index on vouchers (org_id, date);
create table voucher_lines (
  id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), voucher_id uuid not null references vouchers(id), line_no int not null, account_id uuid not null references accounts(id), debit numeric(20,4) not null default 0 check (debit >= 0), credit numeric(20,4) not null default 0 check (credit >= 0),
  currency text, fx_rate numeric(20,8), fx_amount numeric(20,4), party_type text check (party_type in ('candidates','employers','vendors','staff')), party_id uuid, cost_centre_id uuid references cost_centres(id), description text, unique (voucher_id, line_no), check ((debit = 0) <> (credit = 0)), check ((party_type is null) = (party_id is null))
);
create index on voucher_lines (account_id);
create index on voucher_lines (org_id, party_type, party_id);
create table budgets (like _base including all, account_code text not null, starts_on date not null, ends_on date not null, amount numeric(20,4) not null, cost_centre_id uuid references cost_centres(id), check (ends_on >= starts_on));
create table posting_rules (id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), event text not null, version int not null, debit_account text not null, credit_account text not null, narration text not null, is_current bool not null default true, created_by uuid, created_at timestamptz not null default now(), unique (org_id, event, version));
create unique index one_current_rule on posting_rules (org_id, event) where is_current;
create table invoices (
  like _base including all, kind text not null check (kind in ('sales','purchase','credit_note','debit_note')), party_type text not null check (party_type in ('candidates','employers','vendors')), party_id uuid not null, date date not null, due_on date, currency text not null, fx_rate numeric(20,8) not null default 1 check (fx_rate > 0), reference text, notes text, subtotal numeric(20,4) not null default 0, tax numeric(20,4) not null default 0, total numeric(20,4) not null default 0, settled numeric(20,4) not null default 0, corrects_id uuid references invoices(id), voucher_id uuid references vouchers(id), check (settled >= 0 and settled <= total)
);
create table invoice_lines (id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), invoice_id uuid not null references invoices(id) on delete cascade, line_no int not null, description text not null, account_id uuid not null references accounts(id), quantity numeric(20,4) not null check (quantity > 0), unit_price numeric(20,4) not null check (unit_price >= 0), tax_rate_id uuid references tax_rates(id), tax_percent numeric(9,4) not null default 0, net numeric(20,4) not null, tax numeric(20,4) not null, cost_centre_id uuid references cost_centres(id), unique (invoice_id, line_no));
create table settlements (
  like _base including all, kind text not null check (kind in ('receipt','payment','refund')), party_type text not null check (party_type in ('candidates','employers','vendors','staff')), party_id uuid not null, date date not null, account_id uuid not null references accounts(id), currency text not null, fx_rate numeric(20,8) not null default 1 check (fx_rate > 0), amount numeric(20,4) not null check (amount > 0), method text not null check (method in ('cash','bank_transfer','cheque','wallet','card')), reference text, purpose text not null, event text, refund_of_id uuid references settlements(id), refunded numeric(20,4) not null default 0, expense_claim_id uuid references expense_claims(id), voucher_id uuid references vouchers(id), check (refunded >= 0 and refunded <= amount)
);
create table settlement_allocations (settlement_id uuid not null references settlements(id), invoice_id uuid not null references invoices(id), org_id uuid not null references organizations(id), amount numeric(20,4) not null check (amount > 0), voucher_id uuid references vouchers(id), primary key (settlement_id, invoice_id));
create table bank_statements (id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), account_id uuid not null references accounts(id), name text not null, closing_balance numeric(20,4), file_hash bytea not null, created_by uuid, created_at timestamptz not null default now(), unique (account_id, file_hash));
create table bank_statement_lines (id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), statement_id uuid not null references bank_statements(id), line_no int not null, date date not null, description text, reference text, amount numeric(20,4) not null check (amount <> 0), voucher_line_id uuid unique references voucher_lines(id), matched_by uuid, matched_at timestamptz, unique (statement_id, line_no));
