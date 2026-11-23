import request from '../request'

export interface DiagnosticItemDetail {
  model: string
  status: 'normal' | 'degraded' | 'uncertain' | 'failed' | 'skipped' | 'stopped' | 'not_run' | 'running' | 'pending'
  predicted_model?: string
  probability?: number
  reason?: string
  error_message?: string
  http_status?: number
  prompt?: string
  response?: string
}

export interface AccountDiagnosticRecord {
  accountId: number | string
  verdict: 'normal' | 'degraded' | 'uncertain' | 'failed' | 'skipped' | 'stopped'
  checkedAt: string
  items: DiagnosticItemDetail[]
}

export interface CodexDiagnosticSwitchLog {
  id: string
  account_id: number | string
  account_name: string
  from_group_ids: (number | string)[]
  from_group_names?: string[]
  to_group_id: number | string
  to_group_name?: string
  verdict: string
  switched_at: string
}

export interface DiagnosticScheduleConfig {
  enabled: boolean
  cron_expression: string
  interval_minutes?: number
  target_account_ids: (number | string)[]
  target_models: string[]
  concurrency: number
  next_run_at?: number | null
  auto_switch_group?: boolean
  normal_group_id?: number | string | null
  degraded_group_id?: number | string | null
}

export interface DiagnosticRunSummary {
  checked_at: string
  total: number
  normal: number
  degraded: number
  uncertain: number
  failed: number
  untested: number
  degraded_account_ids: (number | string)[]
}

export interface CodexDiagnosticScheduleResponse {
  config: DiagnosticScheduleConfig
  summary: DiagnosticRunSummary | null
  history: Record<string, AccountDiagnosticRecord[]>
  switch_logs: CodexDiagnosticSwitchLog[]
}

export interface TicketDiagnostic {
  model: string
  status: 'normal' | 'degraded' | 'uncertain' | 'failed' | 'skipped'
  reason?: string
  error_message?: string
  predicted_model?: string
  probability?: number
  parsed_number_count?: number
  http_status?: number
  prompt?: string
  response?: string
}

export interface RunDiagnosticResponse {
  items: TicketDiagnostic[]
  canceled: boolean
}

/**
 * 获取定时调度配置、上一轮统计汇总、检测历史与流转日志
 */
export function getCodexDiagnosticSchedule() {
  return request<CodexDiagnosticScheduleResponse>({
    url: '/api/admin/accounts/codex-diagnostic/schedule',
    method: 'GET',
  })
}

/**
 * 更新定时检测配置
 */
export function updateCodexDiagnosticSchedule(config: Partial<DiagnosticScheduleConfig>) {
  return request<CodexDiagnosticScheduleResponse>({
    url: '/api/admin/accounts/codex-diagnostic/schedule',
    method: 'POST',
    data: config,
  })
}

/**
 * 上报检测汇总和结果
 */
export function reportCodexDiagnosticSchedule(payload: {
  summary?: DiagnosticRunSummary | null
  records?: AccountDiagnosticRecord[]
}) {
  return request<CodexDiagnosticScheduleResponse>({
    url: '/api/admin/accounts/codex-diagnostic/report',
    method: 'POST',
    data: payload,
  })
}

/**
 * 清空自动分组流转日志
 */
export function clearCodexDiagnosticSwitchLogs() {
  return request<{ cleared: boolean }>({
    url: '/api/admin/accounts/codex-diagnostic/clear-switch-logs',
    method: 'POST',
  })
}

/**
 * 针对单个账号发起即时诊断
 */
export function runCodexDiagnostic(accountId: number | string, models?: string[], signal?: AbortSignal) {
  const accId = String(accountId)
  return request<RunDiagnosticResponse>({
    url: '/api/admin/accounts/codex-diagnostic/run',
    method: 'POST',
    data: {
      account_id: accId,
      models: models && models.length > 0 ? models : undefined,
    },
    signal,
  })
}

/**
 * 获取支持检测的模型列表
 */
export function getCodexDiagnosticModels() {
  return request<string[]>({
    url: '/api/admin/accounts/codex-diagnostic/models',
    method: 'GET',
  })
}
