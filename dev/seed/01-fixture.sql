create schema app;
create schema "Reporting";

create type app.order_status as enum ('pending', 'paid', 'shipped', 'cancelled');

create table app.users (
    id bigint generated always as identity primary key,
    email text not null unique,
    full_name text,
    is_active boolean not null default true,
    created_at timestamptz not null default now(),
    birth_date date,
    external_id uuid,
    profile jsonb,
    tags text[],
    avatar bytea,
    balance numeric(12, 2) not null default 0
);

create table app.orders (
    id bigint generated always as identity primary key,
    user_id bigint not null references app.users (id),
    status app.order_status not null default 'pending',
    total numeric(12, 2) not null,
    created_at timestamptz not null default now()
);
create index orders_user_id_idx on app.orders (user_id);

create table app.order_items (
    order_id bigint not null references app.orders (id),
    line_no int not null,
    sku text not null,
    quantity int not null check (quantity > 0),
    unit_price numeric(12, 2) not null,
    line_total numeric(12, 2) generated always as (quantity * unit_price) stored,
    primary key (order_id, line_no)
);

create table app.audit_log (
    happened_at timestamptz not null default now(),
    actor text,
    message text
);

create table app.big_table (
    id bigint primary key,
    label text not null,
    amount double precision,
    flag boolean,
    created_at timestamptz not null
);

create table "Reporting"."Monthly Summary" (
    "Month" date primary key,
    "Revenue" numeric(14, 2),
    "Note ""quoted""" text
);

insert into app.users (email, full_name, birth_date, external_id, profile, tags, avatar, balance)
values
    ('alice@example.com', 'Alice Nguyễn', '1990-04-11', '6f1c2d4e-1111-4a3b-9c1d-000000000001', '{"theme":"dark","langs":["vi","en"]}', '{admin,beta}', '\xdeadbeef', 120.50),
    ('bob@example.com', 'Bob Trần', '1985-12-01', '6f1c2d4e-1111-4a3b-9c1d-000000000002', '{"theme":"light"}', '{}', null, 0),
    ('carol@example.com', null, null, null, null, null, null, 9999999999.99),
    ('null-string@example.com', 'NULL', null, null, 'null', '{NULL,"NULL"}', '\x', -1.25);

insert into app.orders (user_id, status, total)
values (1, 'paid', 42.00), (1, 'shipped', 10.50), (2, 'pending', 7.25), (3, 'cancelled', 0);

insert into app.order_items (order_id, line_no, sku, quantity, unit_price)
values (1, 1, 'SKU-A', 2, 15.00), (1, 2, 'SKU-B', 1, 12.00), (2, 1, 'SKU-C', 3, 3.50);

insert into app.audit_log (actor, message)
values ('system', 'seeded'), ('alice', 'logged in'), (null, null);

insert into app.big_table (id, label, amount, flag, created_at)
select g, 'row ' || g, g * 1.5, g % 2 = 0, timestamptz '2026-01-01' + g * interval '1 minute'
from generate_series(1, 200000) as g;

insert into "Reporting"."Monthly Summary" values ('2026-01-01', 1234.56, 'first'), ('2026-02-01', null, null);

create view app.active_users as
select id, email, full_name from app.users where is_active;

create materialized view app.user_order_totals as
select u.id as user_id, u.email, coalesce(sum(o.total), 0) as total_spent
from app.users u left join app.orders o on o.user_id = u.id
group by u.id, u.email;

create sequence app.invoice_number_seq start 1000;

create function app.user_order_count(p_user_id bigint) returns bigint
language sql stable
as $$ select count(*) from app.orders where user_id = p_user_id $$;

analyze;

create table app.seed_complete (done boolean primary key default true);
insert into app.seed_complete default values;
