-- Notifications can be put away without losing them, and urgent ones stand out.
alter table notifications add column archived_at timestamptz;
alter table notifications add column priority text not null default 'normal' check (priority in ('normal','high'));
create index notifications_open on notifications (user_id, created_at desc) where archived_at is null;
