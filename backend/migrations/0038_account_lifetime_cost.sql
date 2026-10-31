-- 账号累计 USD 费用独立于请求历史保留，避免清理日志后累计值回退
create table provider_account_usage_totals (
  provider_account_ref text primary key references provider_accounts (id) on delete cascade,
  total_usd numeric(30, 10) not null default 0,
  updated_at timestamptz not null default now(),
  constraint provider_account_usage_totals_amount_ck check (total_usd >= 0)
);

insert into provider_account_usage_totals (provider_account_ref, total_usd)
select account.id, sum(request.cost_amount)
  from model_requests request
  join provider_accounts account on account.id = request.provider_account_ref
 where request.outcome <> 'running'
   and cost_currency = 'USD'
   and cost_amount is not null
 group by account.id;
