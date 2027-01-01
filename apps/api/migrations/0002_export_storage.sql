-- An export stays readable after another storage becomes active, so each one remembers where it was written.
alter table exports add column provider_id uuid references storage_providers(id);
update exports e set provider_id = p.id from storage_providers p where p.org_id = e.org_id and p.is_active;
