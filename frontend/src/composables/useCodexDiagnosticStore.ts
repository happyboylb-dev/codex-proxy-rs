import type {
  AccountDiagnosticRecord,
  CodexDiagnosticSwitchLog,
  DiagnosticItemDetail,
  DiagnosticRunSummary,
} from '@/api'
import { ref } from 'vue'
import {
  clearCodexDiagnosticSwitchLogs,
  getCodexDiagnosticSchedule,
  reportCodexDiagnosticSchedule,
  runCodexDiagnostic,
  updateCodexDiagnosticSchedule,
} from '@/api'
import { getNextCronRun, isValidCron } from '@/utils/cron'

export interface HistorySlot {
  index: number
  record?: AccountDiagnosticRecord
  isPlaceholder: boolean
}

export interface ClientScheduleConfig {
  enabled: boolean
  cronExpression: string
  intervalMinutes?: number
  targetAccountIds: (number | string)[]
  targetModels: string[]
  concurrency: number
  nextRunAt: number | null
  autoSwitchGroup: boolean
  normalGroupId: number | string | null
  degradedGroupId: number | string | null
}

const STORAGE_KEY_HISTORY = 'cpr_account_codex_diagnostic_history_v1'
const STORAGE_KEY_SCHEDULE = 'cpr_account_codex_diagnostic_schedule_v1'
const STORAGE_KEY_LAST_SUMMARY = 'cpr_account_codex_diagnostic_last_summary_v1'
const STORAGE_KEY_SWITCH_LOGS = 'cpr_account_codex_diagnostic_switch_logs_v1'

const MAX_HISTORY_COUNT = 50
const DEFAULT_CRON_EXPRESSION = '*/30 * * * *'

const DEFAULT_TARGET_MODELS = ['gpt-6-astra']

// 全局单例响应式状态
const diagnosticHistory = ref<Record<string, AccountDiagnosticRecord[]>>({})
const lastBatchSummary = ref<DiagnosticRunSummary | null>(null)
const switchLogs = ref<CodexDiagnosticSwitchLog[]>([])

const scheduleConfig = ref<ClientScheduleConfig>({
  enabled: false,
  cronExpression: DEFAULT_CRON_EXPRESSION,
  intervalMinutes: 30,
  targetAccountIds: [],
  targetModels: [...DEFAULT_TARGET_MODELS],
  concurrency: 3,
  nextRunAt: null,
  autoSwitchGroup: false,
  normalGroupId: null,
  degradedGroupId: null,
})

const isExecutingScheduledCheck = ref(false)
const nowTimestamp = ref(Date.now())
let heartbeatTimer: ReturnType<typeof setInterval> | null = null

function calculateNextRunAt(cronExpr: string): number | null {
  const next = getNextCronRun(cronExpr)
  return next ? next.getTime() : null
}

function loadFromStorage() {
  try {
    const rawHistory = localStorage.getItem(STORAGE_KEY_HISTORY)
    if (rawHistory) {
      diagnosticHistory.value = JSON.parse(rawHistory)
    }
  }
  catch (e) {
    console.error('Failed to load codex diagnostic history from storage:', e)
  }

  try {
    const rawSchedule = localStorage.getItem(STORAGE_KEY_SCHEDULE)
    if (rawSchedule) {
      const parsed = JSON.parse(rawSchedule) as Partial<ClientScheduleConfig>
      let cron = parsed.cronExpression
      if (!cron || !isValidCron(cron)) {
        cron = DEFAULT_CRON_EXPRESSION
      }

      const fakeModels = new Set(['gpt-6', 'gpt-5.6', 'gpt-5.3-codex', 'gpt-5.2', 'gpt-5.1'])
      let loadedModels = Array.isArray(parsed.targetModels) && parsed.targetModels.length > 0
        ? parsed.targetModels.filter(m => !fakeModels.has(m))
        : [...DEFAULT_TARGET_MODELS]

      if (loadedModels.length === 0) {
        loadedModels = [...DEFAULT_TARGET_MODELS]
      }

      scheduleConfig.value = {
        enabled: parsed.enabled === true,
        cronExpression: cron,
        intervalMinutes: parsed.intervalMinutes || 30,
        targetAccountIds: Array.isArray(parsed.targetAccountIds) ? parsed.targetAccountIds : [],
        targetModels: loadedModels,
        concurrency: Number(parsed.concurrency) || 3,
        nextRunAt: parsed.nextRunAt ? Number(parsed.nextRunAt) : null,
        autoSwitchGroup: parsed.autoSwitchGroup === true,
        normalGroupId: parsed.normalGroupId ? String(parsed.normalGroupId) : null,
        degradedGroupId: parsed.degradedGroupId ? String(parsed.degradedGroupId) : null,
      }
    }
  }
  catch (e) {
    console.error('Failed to load codex diagnostic schedule from storage:', e)
  }

  try {
    const rawSummary = localStorage.getItem(STORAGE_KEY_LAST_SUMMARY)
    if (rawSummary) {
      lastBatchSummary.value = JSON.parse(rawSummary)
    }
  }
  catch (e) {
    console.error('Failed to load codex diagnostic last summary from storage:', e)
  }

  try {
    const rawLogs = localStorage.getItem(STORAGE_KEY_SWITCH_LOGS)
    if (rawLogs) {
      switchLogs.value = JSON.parse(rawLogs)
    }
  }
  catch (e) {
    console.error('Failed to load codex diagnostic switch logs from storage:', e)
  }
}

function persistSwitchLogs() {
  try {
    localStorage.setItem(STORAGE_KEY_SWITCH_LOGS, JSON.stringify(switchLogs.value))
  }
  catch (e) {
    console.error('Failed to save codex diagnostic switch logs to storage:', e)
  }
}

function persistHistory() {
  try {
    localStorage.setItem(STORAGE_KEY_HISTORY, JSON.stringify(diagnosticHistory.value))
  }
  catch (e) {
    console.error('Failed to save codex diagnostic history to storage:', e)
  }
}

function persistSchedule() {
  try {
    localStorage.setItem(STORAGE_KEY_SCHEDULE, JSON.stringify(scheduleConfig.value))
  }
  catch (e) {
    console.error('Failed to save codex diagnostic schedule to storage:', e)
  }
}

function persistLastSummary() {
  try {
    if (lastBatchSummary.value) {
      localStorage.setItem(STORAGE_KEY_LAST_SUMMARY, JSON.stringify(lastBatchSummary.value))
    }
    else {
      localStorage.removeItem(STORAGE_KEY_LAST_SUMMARY)
    }
  }
  catch (e) {
    console.error('Failed to save codex diagnostic last summary to storage:', e)
  }
}

function setLastSummary(summary: DiagnosticRunSummary | null) {
  lastBatchSummary.value = summary
  persistLastSummary()
  if (summary) {
    // 异步上报至服务端持久化
    void Promise.resolve(
      reportCodexDiagnosticSchedule({
        summary,
        records: [],
      }),
    ).catch((err) => {
      console.debug('Failed to report diagnostic summary to server:', err)
    })
  }
}

function saveRecord(record: AccountDiagnosticRecord) {
  saveRecords([record])
}

function saveRecords(records: AccountDiagnosticRecord[]) {
  const next = { ...diagnosticHistory.value }
  for (const r of records) {
    const key = String(r.accountId)
    const currentList = next[key] ? [...next[key]] : []
    currentList.push(r)
    if (currentList.length > MAX_HISTORY_COUNT) {
      currentList.shift()
    }
    next[key] = currentList
  }
  diagnosticHistory.value = next
  persistHistory()

  // 异步上报检测记录至服务端
  if (records.length > 0) {
    void Promise.resolve(reportCodexDiagnosticSchedule({
      records,
    })).catch((err) => {
      console.debug('Failed to report diagnostic records to server:', err)
    })
  }
}

function getRecord(accountId: number | string): AccountDiagnosticRecord | undefined {
  const key = String(accountId)
  const list = diagnosticHistory.value[key]
  if (!list || list.length === 0)
    return undefined
  return list[list.length - 1]
}

function getRecordHistory(accountId: number | string): AccountDiagnosticRecord[] {
  const key = String(accountId)
  return diagnosticHistory.value[key] || []
}

function getRecentDiagnosticBars(accountId: number | string, totalSlots = 10): HistorySlot[] {
  const key = String(accountId)
  const list = diagnosticHistory.value[key] || []
  const recent = list.slice(-totalSlots)
  const placeholderCount = Math.max(0, totalSlots - recent.length)
  const slots: HistorySlot[] = []

  for (let i = 0; i < placeholderCount; i++) {
    slots.push({
      index: i,
      isPlaceholder: true,
    })
  }

  for (let i = 0; i < recent.length; i++) {
    slots.push({
      index: placeholderCount + i,
      record: recent[i],
      isPlaceholder: false,
    })
  }

  return slots
}

function formatCountdownText(totalSeconds: number): string {
  if (totalSeconds <= 0)
    return '0秒'
  const hours = Math.floor(totalSeconds / 3600)
  const minutes = Math.floor((totalSeconds % 3600) / 60)
  const seconds = totalSeconds % 60
  if (hours > 0) {
    return `${hours}时${minutes}分${seconds}秒`
  }
  if (minutes > 0) {
    return `${minutes}分${seconds}秒`
  }
  return `${seconds}秒`
}

function getAccountCountdown(accountId: number | string): string | null {
  const idStr = String(accountId)
  if (!scheduleConfig.value.enabled)
    return null
  if (!scheduleConfig.value.targetAccountIds.map(String).includes(idStr))
    return null

  if (isExecutingScheduledCheck.value) {
    return '检测中…'
  }

  if (!scheduleConfig.value.nextRunAt || scheduleConfig.value.nextRunAt <= nowTimestamp.value) {
    scheduleConfig.value.nextRunAt = calculateNextRunAt(scheduleConfig.value.cronExpression)
    persistSchedule()
  }

  if (!scheduleConfig.value.nextRunAt) {
    return null
  }

  const remainingMs = scheduleConfig.value.nextRunAt - nowTimestamp.value
  const remainingSeconds = Math.max(0, Math.ceil(remainingMs / 1000))
  return formatCountdownText(remainingSeconds)
}

function getGlobalCountdown(): string | null {
  if (!scheduleConfig.value.enabled)
    return null
  if (isExecutingScheduledCheck.value)
    return '检测中…'
  if (!scheduleConfig.value.nextRunAt || scheduleConfig.value.nextRunAt <= nowTimestamp.value) {
    scheduleConfig.value.nextRunAt = calculateNextRunAt(scheduleConfig.value.cronExpression)
    persistSchedule()
  }
  if (!scheduleConfig.value.nextRunAt)
    return null
  const remainingMs = scheduleConfig.value.nextRunAt - nowTimestamp.value
  const remainingSeconds = Math.max(0, Math.ceil(remainingMs / 1000))
  return formatCountdownText(remainingSeconds)
}

function getGlobalNextRunTimeText(): string | null {
  if (!scheduleConfig.value.enabled)
    return null
  let nextTime = scheduleConfig.value.nextRunAt
  if (!nextTime || nextTime <= nowTimestamp.value) {
    nextTime = calculateNextRunAt(scheduleConfig.value.cronExpression)
    if (nextTime) {
      scheduleConfig.value.nextRunAt = nextTime
      persistSchedule()
    }
  }
  if (!nextTime)
    return null
  const d = new Date(nextTime)
  if (Number.isNaN(d.getTime()))
    return null
  const now = new Date()
  const isToday = d.toDateString() === now.toDateString()
  const hours = String(d.getHours()).padStart(2, '0')
  const mins = String(d.getMinutes()).padStart(2, '0')
  const secs = String(d.getSeconds()).padStart(2, '0')
  if (isToday) {
    return `${hours}:${mins}:${secs}`
  }
  const month = String(d.getMonth() + 1).padStart(2, '0')
  const day = String(d.getDate()).padStart(2, '0')
  return `${month}-${day} ${hours}:${mins}:${secs}`
}

async function executeScheduledRun() {
  if (isExecutingScheduledCheck.value || !scheduleConfig.value.enabled)
    return
  const accountIds = scheduleConfig.value.targetAccountIds
  const models = scheduleConfig.value.targetModels
  if (accountIds.length === 0 || models.length === 0)
    return

  isExecutingScheduledCheck.value = true
  const maxThreads = Math.max(1, Math.min(10, scheduleConfig.value.concurrency || 3))
  let currentIndex = 0
  const updatedRecords: AccountDiagnosticRecord[] = []

  async function processAccount(accId: number | string) {
    const items: DiagnosticItemDetail[] = []
    for (const model of models) {
      try {
        const data = await runCodexDiagnostic(accId, [model])
        const res = data.items?.find(it => it.model === model)
        if (res) {
          items.push({
            model,
            status: res.status,
            predicted_model: res.predicted_model,
            probability: res.probability,
            reason: res.reason,
            error_message: res.error_message,
            http_status: res.http_status,
            prompt: res.prompt,
            response: res.response,
          })
        }
        else {
          items.push({ model, status: 'failed', reason: 'missing_result', error_message: '接口未返回对应模型的检测结果' })
        }
      }
      catch (err: any) {
        items.push({ model, status: 'failed', reason: 'request', error_message: err?.message || '请求异常失败' })
      }
    }

    let verdict: AccountDiagnosticRecord['verdict'] = 'normal'
    if (items.some(it => it.status === 'degraded')) {
      verdict = 'degraded'
    }
    else if (items.some(it => it.status === 'uncertain')) {
      verdict = 'uncertain'
    }
    else if (items.every(it => it.status === 'normal')) {
      verdict = 'normal'
    }
    else {
      verdict = 'failed'
    }

    updatedRecords.push({
      accountId: accId,
      verdict,
      checkedAt: new Date().toISOString(),
      items,
    })
  }

  async function worker() {
    while (currentIndex < accountIds.length) {
      const idx = currentIndex++
      const accId = accountIds[idx]
      if (accId) {
        await processAccount(accId)
      }
    }
  }

  try {
    const workers = Array.from({ length: maxThreads }, () => worker())
    await Promise.all(workers)
    saveRecords(updatedRecords)
    const summary: DiagnosticRunSummary = {
      checked_at: new Date().toISOString(),
      total: accountIds.length,
      normal: updatedRecords.filter(r => r.verdict === 'normal').length,
      degraded: updatedRecords.filter(r => r.verdict === 'degraded').length,
      uncertain: updatedRecords.filter(r => r.verdict === 'uncertain').length,
      failed: updatedRecords.filter(r => r.verdict === 'failed' || r.verdict === 'stopped').length,
      untested: Math.max(0, accountIds.length - updatedRecords.length),
      degraded_account_ids: updatedRecords.filter(r => r.verdict === 'degraded').map(r => r.accountId),
    }
    setLastSummary(summary)
  }
  catch (err) {
    console.error('Scheduled codex diagnostic run error:', err)
  }
  finally {
    isExecutingScheduledCheck.value = false
    scheduleConfig.value.nextRunAt = calculateNextRunAt(scheduleConfig.value.cronExpression)
    persistSchedule()
  }
}

function getScheduleTargetSummary(): DiagnosticRunSummary | null {
  const targetIds = scheduleConfig.value.targetAccountIds
  if (!targetIds || targetIds.length === 0) {
    return lastBatchSummary.value
  }

  let normal = 0
  let degraded = 0
  let uncertain = 0
  let failed = 0
  let untested = 0
  const degradedAccountIds: (number | string)[] = []
  let latestCheckedAt: string | null = null

  for (const accId of targetIds) {
    const list = diagnosticHistory.value[accId]
    const rec = list && list.length > 0 ? list[list.length - 1] : undefined
    if (!rec) {
      untested++
      continue
    }
    if (!latestCheckedAt || new Date(rec.checkedAt).getTime() > new Date(latestCheckedAt).getTime()) {
      latestCheckedAt = rec.checkedAt
    }
    if (rec.verdict === 'normal') {
      normal++
    }
    else if (rec.verdict === 'degraded') {
      degraded++
      degradedAccountIds.push(accId)
    }
    else if (rec.verdict === 'uncertain') {
      uncertain++
    }
    else {
      failed++
    }
  }

  if (!latestCheckedAt && untested === targetIds.length) {
    return lastBatchSummary.value
  }

  return {
    checked_at: latestCheckedAt || (lastBatchSummary.value?.checked_at ?? new Date().toISOString()),
    total: targetIds.length,
    normal,
    degraded,
    uncertain,
    failed,
    untested,
    degraded_account_ids: degradedAccountIds,
  }
}

let isSyncingFromServer = false
let lastServerSyncTime = 0

async function syncFromServer() {
  if (isSyncingFromServer)
    return
  isSyncingFromServer = true
  try {
    const res = await getCodexDiagnosticSchedule()
    if (!res)
      return

    // 1. 同步配置
    if (res.config) {
      let nextRun = res.config.next_run_at ?? null
      if (res.config.enabled && (!nextRun || nextRun <= Date.now())) {
        nextRun = calculateNextRunAt(res.config.cron_expression || DEFAULT_CRON_EXPRESSION)
      }
      scheduleConfig.value = {
        enabled: res.config.enabled === true,
        cronExpression: res.config.cron_expression || DEFAULT_CRON_EXPRESSION,
        intervalMinutes: res.config.interval_minutes || 30,
        targetAccountIds: Array.isArray(res.config.target_account_ids) ? res.config.target_account_ids : [],
        targetModels: Array.isArray(res.config.target_models) && res.config.target_models.length > 0 ? res.config.target_models : ['gpt-6.1-sol'],
        concurrency: res.config.concurrency || 3,
        nextRunAt: nextRun,
        autoSwitchGroup: res.config.auto_switch_group === true,
        normalGroupId: res.config.normal_group_id ?? null,
        degradedGroupId: res.config.degraded_group_id ?? null,
      }
      persistSchedule()
    }

    // 2. 同步上一轮统计结果
    if (res.summary) {
      lastBatchSummary.value = res.summary
      persistLastSummary()
    }

    // 3. 同步各账号检测历史
    if (res.history && Object.keys(res.history).length > 0) {
      const merged: Record<string, AccountDiagnosticRecord[]> = { ...diagnosticHistory.value }
      for (const [idStr, serverList] of Object.entries(res.history)) {
        if (Array.isArray(serverList)) {
          merged[idStr] = serverList
        }
      }
      diagnosticHistory.value = merged
      persistHistory()
    }

    // 4. 同步分组流转日志
    if (Array.isArray(res.switch_logs)) {
      switchLogs.value = res.switch_logs
      persistSwitchLogs()
    }
    lastServerSyncTime = Date.now()
  }
  catch (e) {
    console.debug('Failed to sync codex diagnostic schedule from server:', e)
  }
  finally {
    isSyncingFromServer = false
  }
}

function checkHeartbeat() {
  nowTimestamp.value = Date.now()

  // 每 30 秒与服务端静默同步一次，保证多端状态一致
  if (nowTimestamp.value - lastServerSyncTime > 30000) {
    void syncFromServer()
  }

  if (!scheduleConfig.value.enabled)
    return

  if (!scheduleConfig.value.nextRunAt) {
    scheduleConfig.value.nextRunAt = calculateNextRunAt(scheduleConfig.value.cronExpression)
    persistSchedule()
    return
  }

  if (nowTimestamp.value >= scheduleConfig.value.nextRunAt && !isExecutingScheduledCheck.value) {
    void executeScheduledRun()
  }
}

async function startSchedule(config: {
  accountIds: (number | string)[]
  models: string[]
  cronExpression?: string
  intervalMinutes?: number
  concurrency?: number
  autoSwitchGroup?: boolean
  normalGroupId?: number | string | null
  degradedGroupId?: number | string | null
}) {
  let cron = config.cronExpression?.trim()
  if (!cron || !isValidCron(cron)) {
    const oldMin = Math.max(1, config.intervalMinutes || 30)
    cron = oldMin < 60 ? `*/${oldMin} * * * *` : '0 * * * *'
  }

  const nextRun = calculateNextRunAt(cron)
  const autoSwitch = config.autoSwitchGroup === true
  const normalGId = config.normalGroupId ? String(config.normalGroupId) : null
  const degradedGId = config.degradedGroupId ? String(config.degradedGroupId) : null

  scheduleConfig.value = {
    enabled: true,
    cronExpression: cron,
    intervalMinutes: config.intervalMinutes || 30,
    targetAccountIds: config.accountIds.map(String),
    targetModels: [...config.models],
    concurrency: config.concurrency || 3,
    nextRunAt: nextRun,
    autoSwitchGroup: autoSwitch,
    normalGroupId: normalGId,
    degradedGroupId: degradedGId,
  }
  persistSchedule()

  // 同步更新服务端数据库配置
  try {
    await updateCodexDiagnosticSchedule({
      enabled: true,
      cron_expression: cron,
      interval_minutes: config.intervalMinutes || 30,
      target_account_ids: config.accountIds.map(String),
      target_models: [...config.models],
      concurrency: config.concurrency || 3,
      next_run_at: nextRun,
      auto_switch_group: autoSwitch,
      normal_group_id: normalGId ? String(normalGId) : null,
      degraded_group_id: degradedGId ? String(degradedGId) : null,
    })
  }
  catch (e) {
    console.error('Failed to sync schedule config to server:', e)
    throw e
  }
}

async function stopSchedule() {
  scheduleConfig.value.enabled = false
  scheduleConfig.value.nextRunAt = null
  persistSchedule()

  try {
    await updateCodexDiagnosticSchedule({
      enabled: false,
      cron_expression: scheduleConfig.value.cronExpression,
      interval_minutes: scheduleConfig.value.intervalMinutes || 30,
      target_account_ids: scheduleConfig.value.targetAccountIds.map(String),
      target_models: scheduleConfig.value.targetModels,
      concurrency: scheduleConfig.value.concurrency,
      next_run_at: null,
      auto_switch_group: scheduleConfig.value.autoSwitchGroup,
      normal_group_id: scheduleConfig.value.normalGroupId ? String(scheduleConfig.value.normalGroupId) : null,
      degraded_group_id: scheduleConfig.value.degradedGroupId ? String(scheduleConfig.value.degradedGroupId) : null,
    })
  }
  catch (e) {
    console.error('Failed to sync stop schedule to server:', e)
    throw e
  }
}

async function clearSwitchLogs() {
  switchLogs.value = []
  persistSwitchLogs()
  try {
    await clearCodexDiagnosticSwitchLogs()
  }
  catch (e) {
    console.debug('Failed to clear switch logs on server:', e)
  }
}

// 初始化加载本地缓存并异步从服务端拉取最新数据
loadFromStorage()
void syncFromServer()
if (!heartbeatTimer && typeof window !== 'undefined') {
  heartbeatTimer = setInterval(checkHeartbeat, 1000)
}

export function useCodexDiagnosticStore() {
  return {
    diagnosticHistory,
    scheduleConfig,
    isExecutingScheduledCheck,
    lastBatchSummary,
    switchLogs,
    clearSwitchLogs,
    saveRecord,
    saveRecords,
    getRecord,
    getRecordHistory,
    getRecentDiagnosticBars,
    getAccountCountdown,
    getGlobalCountdown,
    getGlobalNextRunTimeText,
    getScheduleTargetSummary,
    setLastSummary,
    syncFromServer,
    startSchedule,
    stopSchedule,
  }
}
