create table codex_diagnostic_schedule (
    id integer primary key check (id = 1),
    config_json jsonb not null default '{}'::jsonb,
    summary_json jsonb,
    history_json jsonb not null default '{}'::jsonb,
    switch_logs_json jsonb not null default '[]'::jsonb,
    updated_at timestamptz not null default now()
);

insert into codex_diagnostic_schedule (id, config_json, summary_json, history_json, switch_logs_json)
values (
    1,
    '{"enabled": false, "cron_expression": "0 * * * *", "interval_minutes": 60, "target_account_ids": [], "target_models": ["gpt-6.1-sol", "gpt-5.6-sol"], "concurrency": 3, "auto_switch_group": false}'::jsonb,
    null,
    '{}'::jsonb,
    '[]'::jsonb
)
on conflict do nothing;
