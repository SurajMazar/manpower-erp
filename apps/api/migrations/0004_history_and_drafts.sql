-- Schools and jobs of a candidate, one row each, and forms that were not finished yet.
create table candidate_education (like _base including all, candidate_id uuid not null references candidates(id), level text not null, institution text not null, field_of_study text, completed_year int check (completed_year between 1940 and 2100), result text);
create index on candidate_education (candidate_id);
create table candidate_experience (like _base including all, candidate_id uuid not null references candidates(id), position text not null, employer text not null, country text, started_on date not null, ended_on date, duties text, check (ended_on is null or ended_on >= started_on));
create index on candidate_experience (candidate_id);
-- Drafts hold personal data, so they are encrypted, belong to one person and disappear by themselves.
create table drafts (org_id uuid not null references organizations(id), user_id uuid not null references users(id), kind text not null, body_enc text not null, updated_at timestamptz not null default now(), primary key (user_id, kind));
