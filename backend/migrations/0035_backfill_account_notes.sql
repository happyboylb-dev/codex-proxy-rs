-- 仅为没有备注的账号保留当前名称，已有备注由用户维护
update provider_accounts
set notes = name
where btrim(coalesce(notes, '')) = ''
  and btrim(name) <> '';
