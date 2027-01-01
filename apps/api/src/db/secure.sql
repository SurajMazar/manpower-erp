-- Applied after every migration. Safe to run again. This file holds the guarantees that must survive
-- a mistake in application code.
create or replace function app_org() returns uuid language sql stable as $$ select nullif(current_setting('app.org_id', true), '')::uuid $$;

-- A foreign key check ignores row-level security, so a guessed id from another organization would pass it.
create or replace function assert_same_org() returns trigger language plpgsql security definer set search_path = public, pg_temp as $$
declare ref uuid := (to_jsonb(new) ->> tg_argv[0])::uuid; owner uuid;
begin
  if ref is null then return new; end if;
  execute format('select org_id from %I where id = $1', tg_argv[1]) into owner using ref;
  if owner is distinct from new.org_id then raise exception 'cross_org: % does not belong to this organization', tg_argv[0] using errcode = '42501'; end if;
  return new;
end $$;

create or replace function append_only() returns trigger language plpgsql as $$
begin raise exception 'append_only: % cannot be changed or deleted', tg_table_name using errcode = '42501'; end $$;

create or replace function no_delete() returns trigger language plpgsql as $$
begin raise exception 'no_delete: % records are kept', tg_table_name using errcode = '42501'; end $$;

do $$
declare t text; f record; sys_only text[] := array['credentials','sessions','auth_challenges','auth_tokens','mfa_totp','recovery_codes','identities','login_events'];
begin
  for t in select c.relname from pg_class c join pg_namespace n on n.oid = c.relnamespace where n.nspname = 'public' and c.relkind = 'r' and c.relname <> '_sqlx_migrations' loop
    execute format('grant select, insert, update, delete on %I to erp_system', t);
    if t = any(sys_only) or t in ('_base','schedules') then
      execute format('revoke all on %I from erp_app', t);
    else
      execute format('grant select, insert, update, delete on %I to erp_app', t);
    end if;
    if exists (select 1 from information_schema.columns where table_schema = 'public' and table_name = t and column_name = 'org_id') or t = 'organizations' then
      execute format('alter table %I enable row level security', t);
      execute format('drop policy if exists tenant on %I', t);
      execute format('create policy tenant on %I to erp_app using (%s = app_org()) with check (%s = app_org())', t, case when t = 'organizations' then 'id' else 'org_id' end, case when t = 'organizations' then 'id' else 'org_id' end);
      execute format('drop policy if exists system on %I', t);
      execute format('create policy system on %I to erp_system using (true) with check (true)', t);
    end if;
  end loop;
  -- LIKE does not copy foreign keys, so the common ones are added here.
  for t in select table_name from information_schema.columns where table_schema = 'public' and column_name = 'version' and table_name in (select table_name from information_schema.columns where table_schema = 'public' and column_name = 'archived_at') and table_name <> '_base' loop
    if not exists (select 1 from pg_constraint where conname = t || '_org_fk') then
      execute format('alter table %I add constraint %I foreign key (org_id) references organizations(id)', t, t || '_org_fk');
      execute format('alter table %I add constraint %I foreign key (branch_id) references branches(id)', t, t || '_branch_fk');
      execute format('alter table %I add constraint %I foreign key (department_id) references departments(id)', t, t || '_department_fk');
      execute format('alter table %I add constraint %I foreign key (assigned_to) references users(id)', t, t || '_assigned_fk');
    end if;
  end loop;
  for f in
    select con.conrelid::regclass::text as tbl, att.attname as col, con.confrelid::regclass::text as ref
    from pg_constraint con join pg_attribute att on att.attrelid = con.conrelid and att.attnum = con.conkey[1]
    where con.contype = 'f' and con.connamespace = 'public'::regnamespace and array_length(con.conkey, 1) = 1
      and exists (select 1 from information_schema.columns c where c.table_schema = 'public' and c.table_name = con.conrelid::regclass::text and c.column_name = 'org_id')
      and exists (select 1 from information_schema.columns c where c.table_schema = 'public' and c.table_name = con.confrelid::regclass::text and c.column_name = 'org_id')
  loop
    execute format('drop trigger if exists %I on %I', 'same_org_' || f.col, f.tbl);
    execute format('create trigger %I before insert or update of %I on %I for each row execute function assert_same_org(%L, %L)', 'same_org_' || f.col, f.col, f.tbl, f.col, f.ref);
  end loop;
  foreach t in array array['audit_logs','custody_events','application_events','approvals'] loop
    execute format('drop trigger if exists append_only on %I', t);
    execute format('create trigger append_only before update or delete on %I for each row execute function append_only()', t);
    execute format('revoke update, delete on %I from erp_app', t);
  end loop;
  foreach t in array array['passports','passport_dispatches','vouchers','demand_approvals','applications','invoices','settlements','documents','document_versions','fiscal_years','accounts','workflow_versions','candidates'] loop
    execute format('drop trigger if exists no_delete on %I', t);
    execute format('create trigger no_delete before delete on %I for each row execute function no_delete()', t);
  end loop;
end $$;
revoke insert, update, delete on organizations from erp_app;
grant update (name, name_ne) on organizations to erp_app;
revoke delete on users from erp_app;
-- Requests may not make anyone a super administrator.
revoke insert, update on users from erp_app;
grant insert (id, org_id, kind, email, name, status, branch_id, department_id, staff_id, locale, mfa_required, created_by) on users to erp_app;
grant update (name, status, branch_id, department_id, staff_id, locale, mfa_required, prefs, updated_at) on users to erp_app;
grant usage on all sequences in schema public to erp_app, erp_system;
revoke create on schema public from public;

-- Custody: each event is checked against the current state while the passport row is locked, then
-- becomes the current state. Two people cannot move the same passport at the same time.
create or replace function custody_insert() returns trigger language plpgsql as $$
declare p passports%rowtype; target text;
begin
  select * into p from passports where id = new.passport_id for update;
  if not found then raise exception 'custody: passport not found' using errcode = 'P0001'; end if;
  new.seq := p.custody_seq + 1; new.from_state := p.custody_state; new.from_location_id := p.location_id;
  new.branch_id := coalesce(new.branch_id, p.custody_branch_id, p.branch_id);
  target := case
    when new.kind = 'received_virtual' and p.custody_state is null then 'virtual'
    when new.kind = 'received' and (p.custody_state is null or p.custody_state in ('virtual','with_candidate')) then 'in_office'
    when new.kind in ('location_assigned','location_changed') and p.custody_state = 'in_office' then 'in_office'
    when new.kind = 'checked_out' and p.custody_state = 'in_office' then 'checked_out'
    when new.kind = 'checked_in' and p.custody_state = 'checked_out' then 'in_office'
    when new.kind = 'dispatched' and p.custody_state = 'in_office' then 'dispatched'
    when new.kind = 'returned' and p.custody_state = 'dispatched' then 'in_office'
    when new.kind = 'handed_to_candidate' and p.custody_state in ('in_office','dispatched') then 'with_candidate'
    when new.kind = 'reported_lost' and p.custody_state in ('in_office','checked_out','dispatched') then 'lost'
    when new.kind = 'recovered' and p.custody_state = 'lost' then 'in_office'
    when new.kind in ('reported_damaged','incident_opened','incident_resolved') and p.custody_state is not null then p.custody_state
    when new.kind = 'correction' and p.custody_state is not null and new.corrects_id is not null and new.reason is not null then new.to_state
  end;
  if target is null then raise exception 'custody: “%” is not possible while the passport is %', replace(new.kind, '_', ' '), coalesce(replace(p.custody_state, '_', ' '), 'unregistered') using errcode = 'P0001'; end if;
  new.to_state := target;
  if target <> 'in_office' then new.location_id := null;
  elsif new.kind not in ('received','location_assigned','location_changed','checked_in','returned','recovered','correction') then new.location_id := p.location_id; end if;
  if new.location_id is not null and not exists (select 1 from storage_locations l where l.id = new.location_id and l.branch_id = new.branch_id and l.archived_at is null) then
    raise exception 'custody: the storage location is not in this branch' using errcode = 'P0001';
  end if;
  return new;
end $$;
drop trigger if exists custody_check on custody_events;
create trigger custody_check before insert on custody_events for each row execute function custody_insert();
create or replace function custody_apply() returns trigger language plpgsql as $$
begin
  update passports set custody_state = new.to_state, custody_seq = new.seq, custody_at = new.occurred_at, location_id = new.location_id, custody_branch_id = new.branch_id, updated_at = now(),
    custody_recipient = case when new.to_state in ('checked_out','dispatched','with_candidate') then coalesce(new.recipient, custody_recipient) end where id = new.passport_id;
  return null;
end $$;
drop trigger if exists custody_apply on custody_events;
create trigger custody_apply after insert on custody_events for each row execute function custody_apply();
create or replace function custody_guard() returns trigger language plpgsql as $$
begin
  if pg_trigger_depth() < 2 and (new.custody_state, new.custody_seq, new.location_id, new.custody_recipient, new.custody_branch_id) is distinct from (old.custody_state, old.custody_seq, old.location_id, old.custody_recipient, old.custody_branch_id) then
    raise exception 'custody: the current state only changes through a custody event' using errcode = '42501';
  end if;
  return new;
end $$;
drop trigger if exists custody_guard on passports;
create trigger custody_guard before update on passports for each row execute function custody_guard();

-- Vouchers: balanced, inside an open period, and frozen once posted.
create or replace function voucher_guard() returns trigger language plpgsql as $$
declare d numeric; c numeric; n int; y fiscal_years%rowtype; locked timestamptz;
begin
  if tg_op = 'INSERT' then
    if new.status = 'posted' then raise exception 'ledger: a voucher is posted after its lines are added' using errcode = 'P0001'; end if;
    return new;
  end if;
  if old.status = 'posted' then
    if old.reversed_by_id is null and new.reversed_by_id is not null and (to_jsonb(new) - 'reversed_by_id' - 'reverse_reason' - 'updated_at') = (to_jsonb(old) - 'reversed_by_id' - 'reverse_reason' - 'updated_at') then return new; end if;
    raise exception 'ledger: a posted voucher cannot be changed; reverse it instead' using errcode = '42501';
  end if;
  if old.status = 'cancelled' then raise exception 'ledger: a cancelled voucher cannot be changed' using errcode = '42501'; end if;
  if new.status = 'posted' then
    select coalesce(sum(debit),0), coalesce(sum(credit),0), count(*) into d, c, n from voucher_lines where voucher_id = new.id;
    if n < 2 or d <> c or d = 0 then raise exception 'ledger: debit % and credit % must be equal', d, c using errcode = 'P0001'; end if;
    select * into y from fiscal_years where id = new.fiscal_year_id and new.date between starts_on and ends_on for share;
    if not found then raise exception 'ledger: there is no fiscal year for %', new.date using errcode = 'P0001'; end if;
    if y.status = 'closed' then raise exception 'ledger: fiscal year % is closed', y.name using errcode = 'P0001'; end if;
    select locked_at into locked from periods where fiscal_year_id = y.id and new.date between starts_on and ends_on for share;
    if locked is not null and new.type <> 'closing' then raise exception 'ledger: the period containing % is locked', new.date using errcode = 'P0001'; end if;
    if exists (select 1 from voucher_lines l join accounts a on a.id = l.account_id where l.voucher_id = new.id and (a.is_group or not a.is_active)) then raise exception 'ledger: a line uses a group or inactive account' using errcode = 'P0001'; end if;
    new.total := d; new.posted_at := now();
  end if;
  return new;
end $$;
drop trigger if exists voucher_guard on vouchers;
create trigger voucher_guard before insert or update on vouchers for each row execute function voucher_guard();
create or replace function voucher_line_guard() returns trigger language plpgsql as $$
declare s text;
begin
  select status into s from vouchers where id = coalesce(new.voucher_id, old.voucher_id) for update;
  if s <> 'draft' then raise exception 'ledger: lines can only change while the voucher is a draft' using errcode = '42501'; end if;
  if tg_op = 'UPDATE' and new.voucher_id <> old.voucher_id then raise exception 'ledger: a line cannot move to another voucher' using errcode = '42501'; end if;
  return coalesce(new, old);
end $$;
drop trigger if exists voucher_line_guard on voucher_lines;
create trigger voucher_line_guard before insert or update or delete on voucher_lines for each row execute function voucher_line_guard();
create or replace function posting_rule_guard() returns trigger language plpgsql as $$
begin
  if (to_jsonb(new) - 'is_current') <> (to_jsonb(old) - 'is_current') then raise exception 'ledger: posting rules are versioned; add a new version' using errcode = '42501'; end if;
  return new;
end $$;
drop trigger if exists posting_rule_guard on posting_rules;
create trigger posting_rule_guard before update on posting_rules for each row execute function posting_rule_guard();

-- Workflow versions: the graph is frozen once published.
create or replace function workflow_guard() returns trigger language plpgsql as $$
begin
  if old.status <> 'draft' and (new.graph <> old.graph or new.status = 'draft' or new.version <> old.version) then raise exception 'workflow: a published version cannot be changed' using errcode = '42501'; end if;
  return new;
end $$;
drop trigger if exists workflow_guard on workflow_versions;
create trigger workflow_guard before update on workflow_versions for each row execute function workflow_guard();

-- Document versions: only the scan result and the storage place may change.
create or replace function document_version_guard() returns trigger language plpgsql as $$
begin
  if old.erased_at is not null or (to_jsonb(new) - 'scan_status' - 'scan_detail' - 'provider_id' - 'erased_at') <> (to_jsonb(old) - 'scan_status' - 'scan_detail' - 'provider_id' - 'erased_at') then raise exception 'document: a stored version cannot be changed' using errcode = '42501'; end if;
  return new;
end $$;
drop trigger if exists document_version_guard on document_versions;
create trigger document_version_guard before update on document_versions for each row execute function document_version_guard();

-- Everything a user may do right now: roles (with inheritance), plus temporary grants that have not expired.
create or replace view user_grants with (security_invoker = true) as
with recursive tree(role_id, source_id) as (
  select id, id from roles where archived_at is null
  union select t.role_id, r.parent_id from tree t join roles r on r.id = t.source_id where r.parent_id is not null
)
select ur.org_id, ur.user_id, rp.permission, rp.scope, ur.branch_id, ur.department_id
from user_roles ur join tree t on t.role_id = ur.role_id join role_permissions rp on rp.role_id = t.source_id
where ur.starts_at <= now() and (ur.expires_at is null or ur.expires_at > now())
union
select org_id, user_id, permission, scope, branch_id, null::uuid from user_permissions where expires_at > now();
grant select on user_grants to erp_app, erp_system;
