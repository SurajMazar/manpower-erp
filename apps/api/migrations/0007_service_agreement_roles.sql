-- Service agreements with employers had no standard role that could open them. The reach is the one each role has for employers.
insert into role_permissions (role_id, org_id, permission, scope)
select r.id, r.org_id, p.permission, e.scope
from roles r
join role_permissions e on e.role_id = r.id and e.permission = 'employer.view'
join (values ('Branch Manager', 'view'), ('Branch Manager', 'create'), ('Branch Manager', 'update'), ('Branch Manager', 'archive'), ('Branch Manager', 'export'),
  ('Compliance Officer', 'view'), ('Compliance Officer', 'create'), ('Compliance Officer', 'update'), ('Compliance Officer', 'archive'), ('Compliance Officer', 'export'), ('Auditor', 'view')) as x (role, verb) on x.role = r.name
cross join lateral (select 'employer_contract.' || x.verb as permission) p
where r.is_builtin and r.archived_at is null
on conflict do nothing;
