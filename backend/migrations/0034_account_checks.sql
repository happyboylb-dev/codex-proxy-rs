create table account_check_plans (
    id text primary key,
    account_id text not null references provider_accounts(id) on delete cascade,
    model_id text not null,
    input_text text not null,
    interval_minutes integer not null check (interval_minutes between 1 and 10080),
    enabled boolean not null default true,
    max_results integer not null default 20 check (max_results between 1 and 100),
    last_run_at timestamptz,
    next_run_at timestamptz,
    created_at timestamptz not null default now(),
    updated_at timestamptz not null default now()
);
create index account_check_plans_due on account_check_plans(enabled, next_run_at) where enabled;

create table account_check_results (
    id text primary key,
    plan_id text not null references account_check_plans(id) on delete cascade,
    status text not null check (status in ('success', 'failed')),
    response_text text,
    error_message text,
    latency_ms bigint,
    started_at timestamptz not null,
    finished_at timestamptz not null
);
create index account_check_results_plan_finished on account_check_results(plan_id, finished_at desc);
