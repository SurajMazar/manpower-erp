-- What colleagues say about a file while it is checked. Kept with the document, never changed.
create table document_comments (id uuid primary key default gen_random_uuid(), org_id uuid not null references organizations(id), document_id uuid not null references documents(id), author_id uuid not null references users(id), body text not null check (char_length(body) between 1 and 2000), created_at timestamptz not null default now());
create index on document_comments (document_id, created_at);
