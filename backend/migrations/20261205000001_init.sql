create extension if not exists postgis;

create table users (
  id uuid primary key,
  phone text unique not null,          -- E.164, e.g. +923001234567
  name text,
  created_at timestamptz not null default now()
);

create table trades (
  id smallserial primary key,
  slug text unique not null,
  name text not null
);

create table worker_profiles (
  user_id uuid primary key references users(id) on delete cascade,
  trade_id smallint not null references trades(id),
  cnic text,                            -- stored, not verified in MVP1
  experience_years smallint,
  bio text,
  base_location geography(Point,4326) not null,
  base_area_name text not null,
  work_radius_km smallint not null default 3 check (work_radius_km in (1,3,5)),
  is_online boolean not null default false,
  last_location geography(Point,4326),
  last_seen_at timestamptz,
  thumbs_up int not null default 0,
  thumbs_down int not null default 0,
  jobs_completed int not null default 0,
  expo_push_token text
);
create index on worker_profiles using gist (base_location);
create index on worker_profiles (trade_id, is_online);

create table customer_profiles (
  user_id uuid primary key references users(id) on delete cascade,
  expo_push_token text
);

create type request_status as enum
  ('open','receiving_offers','accepted','in_progress','completed','rated','expired','cancelled');

create table job_requests (
  id uuid primary key,
  customer_id uuid not null references users(id),
  trade_id smallint not null references trades(id),
  description text,
  voice_key text,                       -- S3 object keys
  media_keys text[] not null default '{}',
  location geography(Point,4326) not null,
  address_text text not null,           -- exact, revealed after accept
  area_name text not null,              -- coarse, shown before accept
  search_radius_km smallint not null check (search_radius_km in (1,3,5)),
  when_slot text not null check (when_slot in ('now','this_evening','tomorrow')),
  status request_status not null default 'open',
  ai_estimate jsonb,                    -- {issue,cause,job,price_min,price_max,duration,trade_slug,confidence}
  accepted_offer_id uuid,
  start_code char(4),
  created_at timestamptz not null default now(),
  radius_expanded_at timestamptz,
  accepted_at timestamptz,
  started_at timestamptz,
  completed_at timestamptz,
  -- additions (see docs/PLAN.md "Decisions")
  cancelled_at timestamptz,
  cancelled_by text check (cancelled_by in ('customer','worker','system')),
  start_code_attempts smallint not null default 0,
  start_code_locked_until timestamptz
);
create index on job_requests using gist (location);
create index on job_requests (status);
create index on job_requests (customer_id, created_at desc);

create type offer_status as enum ('active','withdrawn','accepted','closed');

create table offers (
  id uuid primary key,
  request_id uuid not null references job_requests(id) on delete cascade,
  worker_id uuid not null references users(id),
  price_pkr int not null check (price_pkr between 100 and 500000),
  eta_minutes int not null check (eta_minutes between 5 and 2880),
  voice_key text,
  note text,
  status offer_status not null default 'active',
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now(),
  unique (request_id, worker_id)
);
create index on offers (worker_id, status);

alter table job_requests
  add constraint job_requests_accepted_offer_fk foreign key (accepted_offer_id) references offers(id);

create table request_dispatches (       -- which workers were notified, and skips
  request_id uuid references job_requests(id) on delete cascade,
  worker_id uuid references users(id),
  notified_at timestamptz not null default now(),
  skipped_at timestamptz,
  primary key (request_id, worker_id)
);
create index on request_dispatches (worker_id, notified_at desc);

create table ratings (
  request_id uuid primary key references job_requests(id),
  customer_id uuid not null references users(id),
  worker_id uuid not null references users(id),
  is_positive boolean not null,
  tags text[] not null default '{}',
  comment text,
  created_at timestamptz not null default now()
);

create table otp_codes (
  phone text not null,
  code_hash text not null,
  expires_at timestamptz not null,
  attempts smallint not null default 0
);
create index on otp_codes (phone);

create table refresh_tokens (
  id uuid primary key,
  user_id uuid not null references users(id) on delete cascade,
  token_hash text not null,
  expires_at timestamptz not null,
  revoked_at timestamptz
);
create index on refresh_tokens (user_id);
