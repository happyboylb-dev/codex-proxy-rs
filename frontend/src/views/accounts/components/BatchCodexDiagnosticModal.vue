<script setup lang="ts">
import type {
  Account,
  AccountDiagnosticRecord,
  AccountGroupRef,
  DiagnosticItemDetail,
} from '@/api'
import { ZButton, ZDialog, ZInput, ZSelect } from '@codex-proxy/ui'
import {
  ArrowRight,
  Clock,
  Play,
  RotateCcw,
  Save,
  Square,
  Trash2,
} from '@lucide/vue'
import { computed, ref, useId, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { getAccountModels, refreshAccountModels, runCodexDiagnostic } from '@/api'
import { useCodexDiagnosticStore } from '@/composables/useCodexDiagnosticStore'
import { notification as ZNotification } from '@/plugins/notification'
import { formatCronNextRun, isValidCron } from '@/utils/cron'
import CodexDiagnosticModelPicker from './CodexDiagnosticModelPicker.vue'

const props = defineProps<{
  accounts: Account[]
  selectedAccountIds?: string[]
  groups: AccountGroupRef[]
  initialTab?: 'setup' | 'results' | 'switch_logs'
}>()

const open = defineModel<boolean>({ default: false })
const accountSelectionId = useId()

const { t } = useI18n({ useScope: 'global' })
const {
  scheduleConfig,
  lastBatchSummary,
  switchLogs,
  clearSwitchLogs,
  reportBatchResult,
  setLastSummary,
  getRecord,
  startSchedule,
  stopSchedule,
} = useCodexDiagnosticStore()

const currentTab = ref<'setup' | 'results' | 'switch_logs'>('setup')

// 过滤出支持检测的 OpenAI 账号
const eligibleAccounts = computed(() => {
  return props.accounts.filter(acc => acc.provider === 'openai')
})

const skippedCount = computed(() => {
  return props.accounts.length - eligibleAccounts.value.length
})

// 模型与并发选项
const availableModels = ref<string[]>([])
const loadingModels = ref(false)
const selectedModels = ref<string[]>(['gpt-6-astra'])
const concurrencyOptions = [1, 2, 3, 5, 8, 10]
const concurrency = ref<number>(3)

// 定时计划配置表单
const enableSchedule = ref(false)
const scheduleCronExpression = ref('*/30 * * * *')
const autoSwitchGroup = ref(false)
const normalGroupId = ref<string>('')
const degradedGroupId = ref<string>('')
const targetAccountIds = ref<Set<string>>(new Set())
const savingSchedule = ref(false)

// 批量执行状态
const batchRunning = ref(false)
const batchCompletedCount = ref(0)
const batchTotalCount = ref(0)
const currentBatchRecords = ref<AccountDiagnosticRecord[]>([])
let abortController: AbortController | null = null

const persistedBatchRecords = computed(() => {
  const targetIds = targetAccountIds.value.size > 0
    ? Array.from(targetAccountIds.value)
    : eligibleAccounts.value.map(account => account.id)
  return targetIds
    .map(accountId => getRecord(accountId))
    .filter((record): record is AccountDiagnosticRecord => Boolean(record))
    .sort((left, right) => new Date(right.checkedAt).getTime() - new Date(left.checkedAt).getTime())
})

const displayBatchRecords = computed(() => {
  return currentBatchRecords.value.length > 0
    ? currentBatchRecords.value
    : persistedBatchRecords.value
})

const cronNextRunPreview = computed(() => {
  return formatCronNextRun(scheduleCronExpression.value)
})

const isScheduleCronValid = computed(() => {
  return isValidCron(scheduleCronExpression.value)
})

const groupSelectOptions = computed(() => [
  { label: '未分配', value: '' },
  ...props.groups.map(g => ({
    label: g.name,
    value: g.id,
  })),
])

watch(() => open.value, async (isOpen) => {
  if (isOpen) {
    if (props.initialTab) {
      currentTab.value = props.initialTab
    }
    // 同步现有配置
    enableSchedule.value = scheduleConfig.value.enabled
    scheduleCronExpression.value = scheduleConfig.value.cronExpression || '*/30 * * * *'
    concurrency.value = scheduleConfig.value.concurrency || 3
    autoSwitchGroup.value = scheduleConfig.value.autoSwitchGroup || false
    normalGroupId.value = scheduleConfig.value.normalGroupId ? String(scheduleConfig.value.normalGroupId) : ''
    degradedGroupId.value = scheduleConfig.value.degradedGroupId ? String(scheduleConfig.value.degradedGroupId) : ''

    // 同步已保存的目标模型
    if (scheduleConfig.value.targetModels && scheduleConfig.value.targetModels.length > 0) {
      const fakeModels = new Set(['gpt-6', 'gpt-5.6', 'gpt-5.3-codex', 'gpt-5.2', 'gpt-5.1'])
      const valid = scheduleConfig.value.targetModels.filter(m => !fakeModels.has(m))
      if (valid.length > 0) {
        selectedModels.value = valid
      }
    }

    // 初始化已勾选目标账号
    if (props.selectedAccountIds && props.selectedAccountIds.length > 0) {
      targetAccountIds.value = new Set(props.selectedAccountIds.filter(id => eligibleAccounts.value.some(a => a.id === id)))
    }
    else if (scheduleConfig.value.targetAccountIds.length > 0) {
      const matched = scheduleConfig.value.targetAccountIds.map(String).filter(id => eligibleAccounts.value.some(a => String(a.id) === id))
      targetAccountIds.value = new Set(matched.length > 0 ? matched : eligibleAccounts.value.map(a => a.id))
    }
    else {
      targetAccountIds.value = new Set(eligibleAccounts.value.map(a => a.id))
    }

    currentBatchRecords.value = []

    await loadModels(false)
  }
  else {
    cancelBatch()
  }
})

/**
 * 监听 accounts 变化，确保异步账号到达后能及时拉取模型
 */
watch(() => eligibleAccounts.value.length, async (len) => {
  if (open.value && len > 0 && availableModels.value.length === 0) {
    if (targetAccountIds.value.size === 0) {
      targetAccountIds.value = new Set(eligibleAccounts.value.map(a => a.id))
    }
    await loadModels(false)
  }
})

const DEFAULT_REAL_CODEX_MODELS = [
  'gpt-6-astra',
  'gpt-6.1-sol',
  'gpt-6-sol',
  'gpt-6-luna',
  'gpt-5.6-sol',
  'gpt-5.6-terra',
  'gpt-5.6-luna',
]

/**
 * 与“测试连接”使用完全相同的方式动态拉取可用模型
 */
async function loadModels(refresh = false) {
  loadingModels.value = true
  try {
    const candidates = eligibleAccounts.value.filter(a => targetAccountIds.value.has(a.id))
    const accountQueue = candidates.length > 0 ? candidates : eligibleAccounts.value

    let fetchedModels: string[] = []
    const fetcher = refresh ? refreshAccountModels : getAccountModels

    // 1. 尝试从前几个有效账号的接口获取上游模型（与“测试连接”完全一致）
    for (const acc of accountQueue.slice(0, 5)) {
      try {
        const res = await fetcher({ accountId: acc.id })
        const list = (res.models ?? []).map(m => m.id).filter(Boolean)
        if (list.length > 0) {
          fetchedModels = list
          break
        }
      }
      catch (e) {
        console.warn(`Failed to fetch models for account ${acc.id}:`, e)
      }
    }

    // 2. 若接口未返回（如离线凭据），优先从系统已有账号的真实使用记录中提取模型
    if (fetchedModels.length === 0) {
      const modelsFromUsage = new Set<string>()
      for (const acc of eligibleAccounts.value) {
        if (acc.usage?.models) {
          for (const m of acc.usage.models) {
            if (m.model && m.model !== 'codex-auto-review') {
              modelsFromUsage.add(m.model)
            }
          }
        }
      }
      if (modelsFromUsage.size > 0) {
        // 保持稳定且自然的排序：优先 gpt-6-astra, gpt-6.1-sol
        fetchedModels = DEFAULT_REAL_CODEX_MODELS.filter(m => modelsFromUsage.has(m))
        for (const m of modelsFromUsage) {
          if (!fetchedModels.includes(m)) {
            fetchedModels.push(m)
          }
        }
      }
    }

    // 3. 兜底使用系统支持的真实指纹模型列表，杜绝任何假模型
    if (fetchedModels.length > 0) {
      availableModels.value = fetchedModels
    }
    else {
      availableModels.value = [...DEFAULT_REAL_CODEX_MODELS]
    }

    // 自动对齐选中项
    if (selectedModels.value.length === 0 || !selectedModels.value.some(m => availableModels.value.includes(m))) {
      const preferred = availableModels.value.find(m => m === 'gpt-6-astra' || m === 'gpt-6.1-sol')
      selectedModels.value = preferred ? [preferred] : [availableModels.value[0]]
    }
  }
  finally {
    loadingModels.value = false
  }
}

function applyPresetCron(expr: string) {
  scheduleCronExpression.value = expr
}

function selectAllEligible() {
  targetAccountIds.value = new Set(eligibleAccounts.value.map(a => a.id))
}

function clearAccountSelection() {
  targetAccountIds.value = new Set()
}

function toggleAccount(id: string) {
  const next = new Set(targetAccountIds.value)
  if (next.has(id)) {
    next.delete(id)
  }
  else {
    next.add(id)
  }
  targetAccountIds.value = next
}

async function handleSaveScheduleConfig() {
  if (savingSchedule.value)
    return

  if (enableSchedule.value) {
    if (targetAccountIds.value.size === 0) {
      ZNotification.warning({ message: '请至少选择一个目标检测账号' })
      return
    }
    if (selectedModels.value.length === 0) {
      ZNotification.warning({ message: '请至少选择一个检测模型' })
      return
    }
    if (!isScheduleCronValid.value) {
      ZNotification.warning({ message: 'Cron 表达式格式不正确' })
      return
    }
  }

  savingSchedule.value = true
  try {
    const accountIds = Array.from(targetAccountIds.value)
    if (enableSchedule.value) {
      await startSchedule({
        accountIds,
        models: selectedModels.value,
        cronExpression: scheduleCronExpression.value,
        concurrency: concurrency.value,
        autoSwitchGroup: autoSwitchGroup.value,
        normalGroupId: normalGroupId.value || null,
        degradedGroupId: degradedGroupId.value || null,
      })
      ZNotification.success({ message: '定时全天候检测计划已保存并启动' })
    }
    else {
      await stopSchedule()
      ZNotification.success({ message: '定时检测计划已停用' })
    }
  }
  catch (err: any) {
    ZNotification.error({ message: err?.message || '保存定时检测计划失败' })
  }
  finally {
    savingSchedule.value = false
  }
}

async function handleStopSchedule() {
  if (savingSchedule.value)
    return
  savingSchedule.value = true
  try {
    await stopSchedule()
    enableSchedule.value = false
    ZNotification.success({ message: t('accounts.diagnostic.banner.stopSuccess') })
  }
  catch (err: any) {
    ZNotification.error({ message: err?.message || '停止定时检测任务失败' })
  }
  finally {
    savingSchedule.value = false
  }
}

async function startBatchDiagnostic() {
  const selectedAccounts = eligibleAccounts.value.filter(a => targetAccountIds.value.has(a.id))
  if (selectedAccounts.length === 0 || selectedModels.value.length === 0)
    return

  // 如果用户勾选了定时全天候检测，在批量启动时一并保存并生效调度配置
  if (enableSchedule.value && isScheduleCronValid.value) {
    const accountIds = Array.from(targetAccountIds.value)
    void startSchedule({
      accountIds,
      models: selectedModels.value,
      cronExpression: scheduleCronExpression.value,
      concurrency: concurrency.value,
      autoSwitchGroup: autoSwitchGroup.value,
      normalGroupId: normalGroupId.value || null,
      degradedGroupId: degradedGroupId.value || null,
    }).then(() => {
      ZNotification.success({ message: '批量检测已启动，后台定时检测任务已同步开启' })
    }).catch((err) => {
      console.warn('Failed to start schedule on batch run:', err)
    })
  }

  const exhaustedAccounts = selectedAccounts.filter(a => a.status === 'quota_exhausted')
  const accountList = selectedAccounts.filter(a => a.status !== 'quota_exhausted')

  currentTab.value = 'results'
  // 开始下一次测试时，立即清空上一次测试的消息与汇总
  setLastSummary(null)
  currentBatchRecords.value = []

  if (accountList.length === 0) {
    await reportBatchResult({
      checked_at: new Date().toISOString(),
      total: selectedAccounts.length,
      normal: 0,
      degraded: 0,
      uncertain: 0,
      failed: 0,
      untested: selectedAccounts.length,
      degraded_account_ids: [],
    }, [])
    ZNotification.info({
      message: t('accounts.diagnostic.batchModal.allSkippedQuotaExhausted', { count: exhaustedAccounts.length }),
    })
    return
  }

  batchRunning.value = true
  batchCompletedCount.value = 0
  batchTotalCount.value = accountList.length
  abortController = new AbortController()

  const maxWorkers = Math.max(1, Math.min(10, concurrency.value || 3))
  let nextIndex = 0
  let backendSkippedCount = 0
  const accumulatedRecords: AccountDiagnosticRecord[] = []

  async function worker() {
    while (nextIndex < accountList.length) {
      if (abortController?.signal.aborted)
        break
      const index = nextIndex++
      const account = accountList[index]
      if (!account)
        break

      const accountItems: DiagnosticItemDetail[] = []
      for (const model of selectedModels.value) {
        if (abortController?.signal.aborted)
          break
        try {
          const resp = await runCodexDiagnostic(account.id, [model], abortController?.signal)
          const diag = resp?.items?.find(it => it.model === model)
          if (diag) {
            accountItems.push({
              model,
              status: diag.status,
              predicted_model: diag.predicted_model,
              probability: diag.probability,
              reason: diag.reason,
              error_message: diag.error_message,
              http_status: diag.http_status,
              prompt: diag.prompt,
              response: diag.response,
            })
          }
          else {
            accountItems.push({
              model,
              status: 'failed',
              reason: 'missing_result',
              error_message: '未获取结果',
            })
          }
        }
        catch (err: any) {
          if (abortController?.signal.aborted)
            break
          accountItems.push({
            model,
            status: 'failed',
            reason: 'request_error',
            error_message: err?.message || '请求异常',
          })
        }
      }

      if (accountItems.length > 0 && accountItems.every(it => it.status === 'skipped')) {
        backendSkippedCount++
        batchCompletedCount.value++
        continue
      }

      let verdict: AccountDiagnosticRecord['verdict'] = 'normal'
      if (accountItems.some(it => it.status === 'degraded')) {
        verdict = 'degraded'
      }
      else if (accountItems.some(it => it.status === 'uncertain')) {
        verdict = 'uncertain'
      }
      else if (accountItems.length > 0 && accountItems.every(it => it.status === 'normal')) {
        verdict = 'normal'
      }
      else {
        verdict = 'failed'
      }

      const rec: AccountDiagnosticRecord = {
        accountId: account.id,
        verdict,
        checkedAt: new Date().toISOString(),
        items: accountItems,
      }
      accumulatedRecords.push(rec)
      currentBatchRecords.value.push(rec)
      batchCompletedCount.value++
    }
  }

  try {
    const workerPromises = Array.from({ length: maxWorkers }, () => worker())
    await Promise.all(workerPromises)

    const skippedCount = exhaustedAccounts.length + backendSkippedCount
    const summary = {
      checked_at: new Date().toISOString(),
      total: selectedAccounts.length,
      normal: accumulatedRecords.filter(r => r.verdict === 'normal').length,
      degraded: accumulatedRecords.filter(r => r.verdict === 'degraded').length,
      uncertain: accumulatedRecords.filter(r => r.verdict === 'uncertain').length,
      failed: accumulatedRecords.filter(r => r.verdict === 'failed').length,
      untested: Math.max(0, selectedAccounts.length - accumulatedRecords.length),
      degraded_account_ids: accumulatedRecords.filter(r => r.verdict === 'degraded').map(r => r.accountId),
    }

    if (accumulatedRecords.length > 0 || skippedCount > 0) {
      await reportBatchResult(summary, accumulatedRecords)
    }

    if (skippedCount > 0) {
      ZNotification.info({
        message: t('accounts.diagnostic.batchModal.skippedQuotaExhaustedNotice', { count: skippedCount }),
      })
    }
  }
  finally {
    batchRunning.value = false
    abortController = null
  }
}

function cancelBatch() {
  if (abortController) {
    abortController.abort()
    abortController = null
  }
  batchRunning.value = false
}

function clearBatchResults() {
  setLastSummary(null)
  currentBatchRecords.value = []
}

function getAccount(accId: string | number) {
  return props.accounts.find(a => String(a.id) === String(accId))
}

function getAccountLabel(accId: string | number, fallback?: string): string {
  const found = getAccount(accId)
  return found?.email?.trim() || found?.name?.trim() || fallback?.trim() || '—'
}

function getAccountName(accId: string | number): string {
  return getAccount(accId)?.name?.trim() || '—'
}

function getAccountNotes(accId: string | number): string {
  return getAccount(accId)?.notes?.trim() || '—'
}

function getAccountTooltip(acc?: Account | null): string {
  if (!acc)
    return ''
  const parts: string[] = []
  const mainLabel = acc.email?.trim() || acc.name?.trim() || String(acc.id)
  parts.push(mainLabel)

  if (acc.name && acc.email && acc.name.trim() !== acc.email.trim()) {
    parts.push(`名称: ${acc.name.trim()}`)
  }
  if (acc.notes?.trim()) {
    parts.push(`备注: ${acc.notes.trim()}`)
  }
  if (parts.length > 1) {
    return parts.join('\n')
  }
  return mainLabel
}

function getAccountTooltipById(accId: string | number): string {
  return getAccountTooltip(getAccount(accId))
}

function getDiagnosticStatusLabel(status: DiagnosticItemDetail['status']): string {
  const key = `accounts.diagnostic.status.${status}`
  const translated = t(key)
  return translated === key ? status : translated
}

function getDiagnosticResultText(item: DiagnosticItemDetail): string {
  if (item.status === 'failed') {
    return item.error_message || item.reason || '—'
  }
  if (item.predicted_model) {
    const probability = typeof item.probability === 'number'
      ? ` (${Math.round(item.probability * 100)}%)`
      : ''
    return `${t('accounts.diagnostic.batchModal.resultPrediction', { model: item.predicted_model })}${probability}`
  }
  return item.reason || item.error_message || '—'
}

function statusBadgeClass(status: string) {
  switch (status) {
    case 'normal':
      return 'bg-emerald-50 text-emerald-700 border-emerald-200 dark:bg-emerald-950/40 dark:text-emerald-300 dark:border-emerald-800'
    case 'degraded':
      return 'bg-red-50 text-red-700 border-red-200 dark:bg-red-950/40 dark:text-red-300 dark:border-red-800'
    case 'uncertain':
    case 'failed':
      return 'bg-amber-50 text-amber-700 border-amber-200 dark:bg-amber-950/40 dark:text-amber-300 dark:border-amber-800'
    default:
      return 'bg-amber-50 text-amber-700 border-amber-200 dark:bg-amber-950/40 dark:text-amber-300 dark:border-amber-800'
  }
}

function formatIso(isoStr?: string) {
  if (!isoStr)
    return '—'
  const d = new Date(isoStr)
  if (Number.isNaN(d.getTime()))
    return '—'
  return d.toLocaleString()
}
</script>

<template>
  <ZDialog
    v-model="open"
    :title="t('accounts.diagnostic.batchModal.title')"
    :description="t('accounts.diagnostic.batchModal.eligibleAccounts', { count: eligibleAccounts.length })"
    width="58rem"
  >
    <!-- 顶部 Tab 切换 -->
    <div class="mb-4 flex items-center justify-between border-b border-z-border pb-3">
      <div class="flex items-center gap-1.5 text-xs">
        <button
          type="button"
          class="rounded px-3 py-1 font-medium transition focus:outline-none focus-visible:ring-2 focus-visible:ring-z-control-outline"
          :class="currentTab === 'setup' ? 'bg-z-primary text-z-text-light-solid' : 'text-z-text-secondary hover:bg-z-bg-text-hover hover:text-z-text'"
          @click="currentTab = 'setup'"
        >
          {{ t('accounts.diagnostic.batchModal.setup') }}
        </button>
        <button
          type="button"
          class="rounded px-3 py-1 font-medium transition focus:outline-none focus-visible:ring-2 focus-visible:ring-z-control-outline"
          :class="currentTab === 'results' ? 'bg-z-primary text-z-text-light-solid' : 'text-z-text-secondary hover:bg-z-bg-text-hover hover:text-z-text'"
          @click="currentTab = 'results'"
        >
          {{ t('accounts.diagnostic.batchModal.results') }}
          <span
            v-if="lastBatchSummary"
            class="ml-1 inline-block size-1.5 rounded-full"
            :class="lastBatchSummary.degraded > 0 ? 'bg-red-500' : 'bg-emerald-500'"
          />
        </button>
        <button
          type="button"
          class="rounded px-3 py-1 font-medium transition focus:outline-none focus-visible:ring-2 focus-visible:ring-z-control-outline"
          :class="currentTab === 'switch_logs' ? 'bg-z-primary text-z-text-light-solid' : 'text-z-text-secondary hover:bg-z-bg-text-hover hover:text-z-text'"
          @click="currentTab = 'switch_logs'"
        >
          {{ t('accounts.diagnostic.batchModal.switchLogs') }}
          <span v-if="switchLogs.length > 0" class="ml-1 rounded-full bg-z-primary-container px-1.5 py-0.2 text-[10px] text-z-primary-on-container">
            {{ switchLogs.length }}
          </span>
        </button>
      </div>

      <span v-if="skippedCount > 0" class="text-xs text-amber-600 dark:text-amber-400">
        {{ t('accounts.diagnostic.batchModal.skippedAccounts', { count: skippedCount }) }}
      </span>
    </div>

    <!-- 阶段 1: 配置与调度 -->
    <div v-if="currentTab === 'setup'" class="grid gap-6 md:grid-cols-[280px_minmax(0,1fr)]">
      <!-- 左侧设置侧边栏 -->
      <div class="flex flex-col gap-4 rounded-lg border border-z-border bg-z-fill-quaternary p-3.5 text-xs">
        <span class="font-semibold text-z-text">
          {{ t('accounts.diagnostic.batchModal.settings') }}
        </span>

        <!-- 并发数 -->
        <div class="flex flex-col gap-1.5" role="group" :aria-label="t('accounts.diagnostic.batchModal.concurrency')">
          <span class="text-z-text-secondary font-medium">
            {{ t('accounts.diagnostic.batchModal.concurrency') }}
          </span>
          <div class="grid grid-cols-6 gap-1">
            <button
              v-for="threads in concurrencyOptions"
              :key="threads"
              type="button"
              class="rounded py-1 text-xs font-medium border transition focus:outline-none focus-visible:ring-2 focus-visible:ring-z-control-outline"
              :class="concurrency === threads ? 'bg-z-primary text-z-text-light-solid border-z-primary' : 'bg-z-bg-container text-z-text border-z-border hover:bg-z-bg-text-hover'"
              @click="concurrency = threads"
            >
              {{ threads }}
            </button>
          </div>
          <p class="text-[11px] text-z-text-tertiary">
            {{ t('accounts.diagnostic.batchModal.concurrencyHint') }}
          </p>
        </div>

        <!-- 定时调度设置 -->
        <div class="border-t border-z-border-secondary pt-3 flex flex-col gap-2">
          <div class="flex items-center justify-between">
            <div>
              <span class="text-z-text font-medium">
                {{ t('accounts.diagnostic.batchModal.scheduleTitle') }}
              </span>
              <p class="text-[11px] text-z-text-tertiary">
                {{ t('accounts.diagnostic.batchModal.scheduleHint') }}
              </p>
            </div>
            <input
              v-model="enableSchedule"
              type="checkbox"
              :aria-label="t('accounts.diagnostic.batchModal.scheduleTitle')"
              class="size-4 rounded border-z-border accent-z-primary"
            >
          </div>

          <div v-if="enableSchedule" class="flex flex-col gap-2 pt-1">
            <span class="text-[11px] text-z-text-secondary font-medium">
              {{ t('accounts.diagnostic.batchModal.scheduleCron') }}
            </span>
            <ZInput
              v-model="scheduleCronExpression"
              :aria-label="t('accounts.diagnostic.batchModal.scheduleCron')"
              placeholder="*/30 * * * *"
              class="font-mono text-xs"
            />
            <p v-if="!isScheduleCronValid" class="text-[11px] text-red-500">
              {{ t('accounts.diagnostic.batchModal.scheduleCronInvalid') }}
            </p>
            <p v-else-if="cronNextRunPreview" class="text-[11px] text-emerald-600 dark:text-emerald-400">
              {{ t('accounts.diagnostic.batchModal.scheduleNextRun', { time: cronNextRunPreview.dateText, countdown: cronNextRunPreview.countdownText }) }}
            </p>

            <!-- 快捷预设 -->
            <div class="flex flex-wrap gap-1 pt-1">
              <button
                type="button"
                class="rounded bg-z-bg-container px-1.5 py-0.5 text-[10px] border border-z-border text-z-text-secondary hover:bg-z-bg-text-hover"
                @click="applyPresetCron('*/15 * * * *')"
              >
                15m
              </button>
              <button
                type="button"
                class="rounded bg-z-bg-container px-1.5 py-0.5 text-[10px] border border-z-border text-z-text-secondary hover:bg-z-bg-text-hover"
                @click="applyPresetCron('*/30 * * * *')"
              >
                30m
              </button>
              <button
                type="button"
                class="rounded bg-z-bg-container px-1.5 py-0.5 text-[10px] border border-z-border text-z-text-secondary hover:bg-z-bg-text-hover"
                @click="applyPresetCron('0 * * * *')"
              >
                1h
              </button>
              <button
                type="button"
                class="rounded bg-z-bg-container px-1.5 py-0.5 text-[10px] border border-z-border text-z-text-secondary hover:bg-z-bg-text-hover"
                @click="applyPresetCron('0 */2 * * *')"
              >
                2h
              </button>
              <button
                type="button"
                class="rounded bg-z-bg-container px-1.5 py-0.5 text-[10px] border border-z-border text-z-text-secondary hover:bg-z-bg-text-hover"
                @click="applyPresetCron('0 0 * * *')"
              >
                00:00
              </button>
            </div>
          </div>
        </div>

        <!-- 自动分组流转设置 -->
        <div class="border-t border-z-border-secondary pt-3 flex flex-col gap-2">
          <div class="flex items-center justify-between">
            <div>
              <span class="text-z-text font-medium">
                {{ t('accounts.diagnostic.batchModal.autoSwitchGroupTitle') }}
              </span>
              <p class="text-[11px] text-z-text-tertiary">
                {{ t('accounts.diagnostic.batchModal.autoSwitchGroupHint') }}
              </p>
            </div>
            <input
              v-model="autoSwitchGroup"
              type="checkbox"
              :aria-label="t('accounts.diagnostic.batchModal.autoSwitchGroupTitle')"
              class="size-4 rounded border-z-border accent-z-primary"
            >
          </div>

          <div v-if="autoSwitchGroup" class="flex flex-col gap-2 pt-1">
            <div class="flex flex-col gap-1">
              <span class="text-[11px] text-z-text-secondary font-medium">
                {{ t('accounts.diagnostic.batchModal.normalGroup') }}
              </span>
              <ZSelect
                v-model="normalGroupId"
                :aria-label="t('accounts.diagnostic.batchModal.normalGroup')"
                :options="groupSelectOptions"
                class="text-xs"
              />
            </div>
            <div class="flex flex-col gap-1">
              <span class="text-[11px] text-z-text-secondary font-medium">
                {{ t('accounts.diagnostic.batchModal.degradedGroup') }}
              </span>
              <ZSelect
                v-model="degradedGroupId"
                :aria-label="t('accounts.diagnostic.batchModal.degradedGroup')"
                :options="groupSelectOptions"
                class="text-xs"
              />
            </div>
          </div>
        </div>

        <div class="flex items-center gap-2">
          <ZButton size="small" type="default" variant="solid" :loading="savingSchedule" @click="handleSaveScheduleConfig">
            <Save class="size-3.5" />
            {{ t('accounts.diagnostic.batchModal.saveScheduleConfig') }}
          </ZButton>

          <ZButton
            v-if="scheduleConfig.enabled"
            size="small"
            type="danger"
            variant="plain"
            :loading="savingSchedule"
            @click="handleStopSchedule"
          >
            <Square class="size-3.5" />
            {{ t('accounts.diagnostic.batchModal.stopScheduleBtn') }}
          </ZButton>
        </div>
      </div>

      <!-- 右侧：模型选择与目标账号勾选 -->
      <div class="flex flex-col gap-4">
        <div>
          <div class="mb-2 flex items-center justify-between">
            <span class="text-xs font-semibold text-z-text">
              {{ t('accounts.diagnostic.singleModal.chooseModels') }}
            </span>
            <div class="flex items-center gap-2.5">
              <button
                type="button"
                class="inline-flex items-center gap-1 text-xs text-z-link hover:underline disabled:opacity-40"
                :disabled="loadingModels || batchRunning"
                @click="loadModels(true)"
              >
                <RotateCcw class="size-3" :class="{ 'animate-spin': loadingModels }" />
                <span>刷新</span>
              </button>
              <span class="text-xs font-medium text-z-primary-text">
                {{ t('accounts.diagnostic.singleModal.selected', { count: selectedModels.length }) }}
              </span>
            </div>
          </div>
          <CodexDiagnosticModelPicker
            v-model="selectedModels"
            :models="availableModels"
            :disabled="batchRunning || loadingModels"
          />
        </div>

        <div class="border-t border-z-border pt-3">
          <div class="flex items-center justify-between mb-2">
            <span class="text-xs font-semibold text-z-text">
              选择目标检测账号 ({{ targetAccountIds.size }} / {{ eligibleAccounts.length }})
            </span>
            <div class="flex items-center gap-2">
              <button
                type="button"
                class="text-xs text-z-link hover:underline"
                @click="selectAllEligible"
              >
                全选
              </button>
              <span class="text-z-text-quaternary">|</span>
              <button
                type="button"
                class="text-xs text-z-link hover:underline"
                @click="clearAccountSelection"
              >
                清空
              </button>
            </div>
          </div>

          <div class="max-h-52 overflow-y-auto rounded-lg border border-z-border bg-z-bg-container divide-y divide-z-border-secondary">
            <label
              v-for="acc in eligibleAccounts"
              :key="acc.id"
              :for="`${accountSelectionId}-${acc.id}`"
              class="flex items-start gap-2 px-3 py-2 text-xs hover:bg-z-bg-text-hover transition cursor-pointer"
            >
              <input
                :id="`${accountSelectionId}-${acc.id}`"
                type="checkbox"
                :checked="targetAccountIds.has(acc.id)"
                class="mt-0.5 size-3.5 shrink-0 rounded border-z-border accent-z-primary"
                @change="toggleAccount(acc.id)"
              >
              <span class="grid min-w-0 flex-1 gap-1 sm:grid-cols-[minmax(0,1.4fr)_minmax(0,1fr)_minmax(0,1fr)] sm:gap-3">
                <span class="min-w-0 break-words text-z-text" :title="acc.email?.trim() || acc.id">
                  {{ acc.email?.trim() || '—' }}
                </span>
                <span class="flex min-w-0 flex-wrap items-center gap-1.5 break-words font-bold text-z-text" :title="acc.name?.trim() || acc.id">
                  <span>{{ acc.name?.trim() || acc.id }}</span>
                  <span
                    v-if="acc.status === 'quota_exhausted'"
                    class="rounded px-1.5 py-0.5 text-[10px] font-medium bg-z-warning-container text-z-warning-on-container"
                  >
                    {{ t('accounts.fields.quotaExhausted') }}
                  </span>
                </span>
                <span
                  class="min-w-0 whitespace-pre-line break-words text-z-text-secondary"
                  :title="acc.notes?.trim()"
                >
                  {{ acc.notes?.trim() || '—' }}
                </span>
              </span>
            </label>
          </div>
        </div>
      </div>
    </div>

    <!-- 阶段 2: 结果概览与批次明细 -->
    <div v-else-if="currentTab === 'results'" class="flex flex-col gap-4">
      <!-- 批量检测中进度指示 -->
      <div v-if="batchRunning" class="flex flex-col gap-2 rounded-lg border border-z-border bg-z-fill-quaternary p-3">
        <div class="flex items-center justify-between text-xs">
          <span class="text-z-primary-text font-medium animate-pulse flex items-center gap-1.5">
            <RotateCcw class="size-3.5 animate-spin" />
            正在批量检测中… (并发: {{ concurrency }})
          </span>
          <span class="font-mono text-z-text-secondary">
            {{ batchCompletedCount }} / {{ batchTotalCount }}
          </span>
        </div>
        <div class="h-2 w-full overflow-hidden rounded-full bg-z-fill-tertiary">
          <div
            class="h-full bg-z-primary transition-all duration-300"
            :style="{ width: `${batchTotalCount > 0 ? (batchCompletedCount / batchTotalCount) * 100 : 0}%` }"
          />
        </div>
      </div>

      <!-- 检测完成后的批次摘要卡片（检测中不展示上一轮残留） -->
      <div v-if="!batchRunning && lastBatchSummary" class="flex flex-col gap-3">
        <div class="flex items-center justify-between text-xs">
          <span class="font-semibold text-z-text">本次检测概览</span>
          <button
            type="button"
            class="flex items-center gap-1 text-z-text-tertiary hover:text-red-500 transition"
            @click="clearBatchResults"
          >
            <Trash2 class="size-3.5" />
            清空本次结果
          </button>
        </div>

        <div class="grid grid-cols-2 gap-3 sm:grid-cols-4">
          <div class="rounded-lg border border-emerald-200 bg-emerald-50/50 p-3 dark:border-emerald-800 dark:bg-emerald-950/20">
            <span class="text-xs text-emerald-700 dark:text-emerald-300 font-medium">正常账号</span>
            <strong class="mt-1 block text-2xl font-bold text-emerald-800 dark:text-emerald-200">{{ lastBatchSummary.normal }}</strong>
          </div>
          <div class="rounded-lg border border-red-200 bg-red-50/50 p-3 dark:border-red-800 dark:bg-red-950/20">
            <span class="text-xs text-red-700 dark:text-red-300 font-medium">降智账号</span>
            <strong class="mt-1 block text-2xl font-bold text-red-800 dark:text-red-200">{{ lastBatchSummary.degraded }}</strong>
          </div>
          <div class="rounded-lg border border-amber-200 bg-amber-50/50 p-3 dark:border-amber-800 dark:bg-amber-950/20">
            <span class="text-xs text-amber-700 dark:text-amber-300 font-medium">异常 / 失败</span>
            <strong class="mt-1 block text-2xl font-bold text-amber-800 dark:text-amber-200">{{ lastBatchSummary.uncertain + lastBatchSummary.failed }}</strong>
          </div>
          <div class="rounded-lg border border-z-border bg-z-fill-quaternary p-3">
            <span class="text-xs text-z-text-secondary font-medium">检测账号总数</span>
            <strong class="mt-1 block text-2xl font-bold text-z-text">{{ lastBatchSummary.total }}</strong>
            <span v-if="lastBatchSummary.untested > 0" class="mt-1 block text-[11px] text-z-text-tertiary">
              {{ t('accounts.diagnostic.batchModal.untestedCount', { count: lastBatchSummary.untested }) }}
            </span>
          </div>
        </div>
      </div>

      <!-- 当前测试中或本次测试的实时账号明细 -->
      <div v-if="displayBatchRecords.length > 0" class="flex flex-col gap-2">
        <div class="flex items-center justify-between text-xs text-z-text-secondary">
          <span class="font-medium">
            {{ batchRunning ? '实时检测进度清单' : '本次检测账号明细' }} ({{ displayBatchRecords.length }} / {{ batchTotalCount || displayBatchRecords.length }})
          </span>
        </div>
        <div class="max-h-96 overflow-y-auto rounded-lg border border-z-border bg-z-bg-container text-xs">
          <div class="hidden grid-cols-[minmax(10rem,1fr)_minmax(10rem,1fr)_minmax(18rem,2fr)] gap-3 border-b border-z-border bg-z-fill-quaternary px-3 py-2 font-medium text-z-text-secondary sm:grid">
            <span>{{ t('accounts.diagnostic.batchModal.resultAccount') }}</span>
            <span>{{ t('accounts.diagnostic.batchModal.resultNotes') }}</span>
            <span>{{ t('accounts.diagnostic.batchModal.resultDetails') }}</span>
          </div>
          <div
            v-for="rec in displayBatchRecords"
            :key="rec.accountId"
            class="grid grid-cols-1 gap-2 border-b border-z-border-secondary px-3 py-3 last:border-b-0 hover:bg-z-bg-text-hover transition sm:grid-cols-[minmax(10rem,1fr)_minmax(10rem,1fr)_minmax(18rem,2fr)] sm:gap-3"
          >
            <div class="min-w-0">
              <div class="flex min-w-0 items-center gap-2">
                <span
                  class="min-w-0 break-words font-medium text-z-text"
                  :title="getAccountTooltipById(rec.accountId)"
                >
                  {{ getAccountLabel(rec.accountId) }}
                </span>
                <span
                  class="shrink-0 rounded px-1.5 py-0.5 text-[10px] font-medium border"
                  :class="statusBadgeClass(rec.verdict)"
                >
                  {{ t(`accounts.diagnostic.verdict.${rec.verdict}`) }}
                </span>
              </div>
              <div class="mt-1 flex min-w-0 flex-wrap items-center gap-x-1 text-[11px]">
                <span class="min-w-0 break-words font-bold text-z-text">{{ getAccountName(rec.accountId) }}</span>
                <span class="font-mono text-z-text-quaternary">· {{ new Date(rec.checkedAt).toLocaleTimeString() }}</span>
              </div>
            </div>
            <div class="min-w-0 break-words text-z-text-secondary sm:pt-0.5">
              <span class="text-[11px] text-z-text-tertiary sm:hidden">{{ t('accounts.diagnostic.batchModal.resultNotes') }}：</span>
              {{ getAccountNotes(rec.accountId) }}
            </div>
            <div class="min-w-0 divide-y divide-z-border-secondary rounded-md bg-z-fill-quaternary px-2 sm:bg-transparent sm:px-0">
              <div
                v-for="item in rec.items"
                :key="`${rec.accountId}-${item.model}`"
                class="flex min-w-0 flex-col gap-1.5 py-1.5 first:pt-0 last:pb-0"
              >
                <div class="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1">
                  <span class="font-mono text-[11px] text-z-text-secondary">{{ item.model }}</span>
                  <span
                    class="rounded px-1.5 py-0.5 text-[10px] font-medium border"
                    :class="statusBadgeClass(item.status)"
                  >
                    {{ getDiagnosticStatusLabel(item.status) }}
                  </span>
                  <span class="min-w-0 break-words text-z-text-secondary">
                    {{ getDiagnosticResultText(item) }}
                  </span>
                  <span v-if="item.http_status" class="font-mono text-[10px] text-z-text-tertiary">
                    HTTP {{ item.http_status }}
                  </span>
                </div>
                <p v-if="item.error_message" class="break-words text-[11px] text-amber-700 dark:text-amber-300">
                  {{ item.error_message }}
                </p>
                <details v-if="item.prompt || item.response" class="text-[11px] text-z-text-secondary">
                  <summary class="cursor-pointer select-none">查看请求与响应内容</summary>
                  <div class="mt-1 space-y-1">
                    <pre v-if="item.prompt" class="max-h-24 overflow-y-auto whitespace-pre-wrap break-all rounded bg-z-bg-container p-1.5 font-mono">{{ item.prompt }}</pre>
                    <pre v-if="item.response" class="max-h-24 overflow-y-auto whitespace-pre-wrap break-all rounded bg-z-bg-container p-1.5 font-mono">{{ item.response }}</pre>
                    <span v-if="!item.response" class="text-z-text-quaternary">无输出内容</span>
                  </div>
                </details>
              </div>
              <div v-if="rec.items.length === 0" class="py-1.5 text-z-text-tertiary">
                —
              </div>
            </div>
          </div>
        </div>
      </div>

      <!-- 空状态 -->
      <div v-else-if="!batchRunning" class="py-12 flex flex-col items-center justify-center text-center text-z-text-tertiary">
        <Clock class="size-8 stroke-1 mb-2 text-z-text-quaternary" />
        <p class="text-xs">暂无可显示的检测结果</p>
        <p class="text-[11px] mt-1 text-z-text-quaternary">可切换至“检测配置”勾选目标账号并开始检测</p>
      </div>
    </div>

    <!-- 阶段 3: 流转记录 -->
    <div v-else-if="currentTab === 'switch_logs'" class="flex flex-col gap-3">
      <div class="flex items-center justify-between text-xs">
        <span class="text-z-text-secondary">
          共 {{ switchLogs.length }} 条自动流转记录
        </span>
        <button
          v-if="switchLogs.length > 0"
          type="button"
          class="flex items-center gap-1 text-red-600 hover:underline dark:text-red-400"
          @click="clearSwitchLogs"
        >
          <Trash2 class="size-3.5" />
          {{ t('accounts.diagnostic.batchModal.clearLogs') }}
        </button>
      </div>

      <div class="max-h-96 overflow-y-auto rounded-lg border border-z-border bg-z-bg-container divide-y divide-z-border-secondary text-xs">
        <div
          v-for="log in switchLogs"
          :key="log.id"
          class="flex items-center justify-between gap-3 px-3 py-2.5 hover:bg-z-bg-text-hover transition"
        >
          <div class="flex min-w-0 flex-1 flex-col gap-0.5">
            <div class="flex min-w-0 flex-wrap items-center gap-2">
              <span
                class="min-w-0 break-words font-semibold text-z-text"
                :title="getAccountTooltipById(log.account_id)"
              >
                {{ getAccountLabel(log.account_id, log.account_name) }}（{{ getAccountName(log.account_id) }}）
              </span>
              <span
                class="rounded px-1.5 py-0.2 text-[10px] font-medium"
                :class="log.verdict === 'normal' ? 'bg-emerald-50 text-emerald-700 dark:bg-emerald-950/50 dark:text-emerald-300' : 'bg-red-50 text-red-700 dark:bg-red-950/50 dark:text-red-300'"
              >
                {{ t(`accounts.diagnostic.verdict.${log.verdict}`) }}
              </span>
            </div>
            <div class="flex items-center gap-1 text-z-text-tertiary">
              <span>{{ log.from_group_names?.join(', ') || '未分组' }}</span>
              <ArrowRight class="size-3" />
              <span class="text-z-text-secondary font-medium">{{ log.to_group_name || '新分组' }}</span>
            </div>
          </div>

          <span class="font-mono text-[11px] text-z-text-quaternary">
            {{ formatIso(log.switched_at) }}
          </span>
        </div>

        <div v-if="switchLogs.length === 0" class="py-12 text-center text-xs text-z-text-tertiary">
          {{ t('accounts.diagnostic.batchModal.emptyLogs') }}
        </div>
      </div>
    </div>

    <template #footer>
      <div class="flex w-full items-center justify-between">
        <span class="text-xs text-z-text-tertiary">
          {{ currentTab === 'setup' ? t('accounts.diagnostic.batchModal.concurrencyHint') : '' }}
        </span>

        <div class="flex items-center gap-2">
          <template v-if="batchRunning">
            <ZButton type="danger" variant="plain" @click="cancelBatch">
              取消检测
            </ZButton>
          </template>

          <template v-else-if="currentTab === 'setup'">
            <ZButton
              type="primary"
              :disabled="targetAccountIds.size === 0 || selectedModels.length === 0"
              @click="startBatchDiagnostic"
            >
              <Play class="size-3.5" />
              {{ t('accounts.diagnostic.batchModal.startBatch', { count: targetAccountIds.size }) }}
            </ZButton>
            <ZButton type="default" variant="solid" @click="open = false">
              {{ t('common.actions.close') }}
            </ZButton>
          </template>

          <template v-else>
            <ZButton @click="currentTab = 'setup'">
              返回设置
            </ZButton>
            <ZButton type="default" variant="solid" @click="open = false">
              {{ t('common.actions.close') }}
            </ZButton>
          </template>
        </div>
      </div>
    </template>
  </ZDialog>
</template>
