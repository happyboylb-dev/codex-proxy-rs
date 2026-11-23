<script setup lang="ts">
import type { Account, AccountDiagnosticRecord, DiagnosticItemDetail, TicketDiagnostic } from '@/api'
import { ZButton, ZDialog } from '@codex-proxy/ui'
import {
  AlertCircle,
  AlertTriangle,
  ArrowLeft,
  ArrowRight,
  BarChart2,
  CheckCircle2,
  ChevronDown,
  Copy,
  Info,
  RotateCcw,
  Sparkles,
  XCircle,
} from '@lucide/vue'
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { getAccountModels, refreshAccountModels, runCodexDiagnostic } from '@/api'
import { useCodexDiagnosticStore } from '@/composables/useCodexDiagnosticStore'
import { useCopyText } from '@/composables/useCopyText'
import CodexDiagnosticModelPicker from './CodexDiagnosticModelPicker.vue'

const props = defineProps<{
  account: Account | null
  initialRecord?: AccountDiagnosticRecord | null
}>()

const open = defineModel<boolean>({ default: false })

const { t } = useI18n({ useScope: 'global' })
const { getRecordHistory, saveRecord } = useCodexDiagnosticStore()

const stage = ref<'setup' | 'results'>('setup')
const diagnosing = ref(false)
const availableModels = ref<string[]>([])
const loadingModels = ref(false)
const selectedModels = ref<string[]>(['gpt-6-astra'])

interface EntryState {
  model: string
  status: 'normal' | 'degraded' | 'uncertain' | 'failed' | 'skipped' | 'running' | 'pending' | 'stopped' | 'not_run'
  result?: TicketDiagnostic
  expanded: boolean
}

const entries = ref<EntryState[]>([])
const activeRecord = ref<AccountDiagnosticRecord | null>(null)
let abortController: AbortController | null = null

const historyRecords = computed<AccountDiagnosticRecord[]>(() => {
  if (!props.account)
    return []
  return getRecordHistory(props.account.id)
})

const countNormal = computed(() => historyRecords.value.filter(r => r.verdict === 'normal').length)
const countDegraded = computed(() => historyRecords.value.filter(r => r.verdict === 'degraded').length)
const countAbnormal = computed(() => historyRecords.value.filter(r => r.verdict !== 'normal' && r.verdict !== 'degraded').length)

const completedCount = computed(() => entries.value.filter(e => e.status !== 'pending' && e.status !== 'running').length)
const currentRunningModel = computed(() => entries.value.find(e => e.status === 'running')?.model ?? '')

watch([() => open.value, () => props.account?.id], async ([isOpen, accountId]) => {
  if (isOpen && props.account && accountId) {
    if (props.initialRecord) {
      loadRecordIntoView(props.initialRecord)
      stage.value = 'results'
    }
    else {
      const history = getRecordHistory(accountId)
      if (history.length > 0) {
        loadRecordIntoView(history[history.length - 1])
        stage.value = 'results'
      }
      else {
        stage.value = 'setup'
      }
    }
    await loadModels(false)
  }
  else {
    cancelDiagnostic()
    availableModels.value = []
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
 * 与“测试连接”使用完全相同的方式获取账号可用模型
 */
async function loadModels(refresh = false) {
  if (!props.account?.id)
    return
  loadingModels.value = true
  try {
    let fetchedModels: string[] = []
    const fetcher = refresh ? refreshAccountModels : getAccountModels
    try {
      const res = await fetcher({ accountId: props.account.id })
      const list = (res.models ?? []).map(m => m.id).filter(Boolean)
      if (list.length > 0) {
        fetchedModels = list
      }
    }
    catch (err) {
      console.warn('Failed to load models via getAccountModels:', err)
    }

    // 若接口未返回，优先从账号的使用记录中提取真实模型
    if (fetchedModels.length === 0 && props.account.usage?.models) {
      const usageModels = props.account.usage.models
        .map(m => m.model)
        .filter(m => m && m !== 'codex-auto-review')
      if (usageModels.length > 0) {
        fetchedModels = DEFAULT_REAL_CODEX_MODELS.filter(m => usageModels.includes(m))
        for (const m of usageModels) {
          if (!fetchedModels.includes(m)) {
            fetchedModels.push(m)
          }
        }
      }
    }

    if (fetchedModels.length > 0) {
      availableModels.value = fetchedModels
    }
    else {
      availableModels.value = [...DEFAULT_REAL_CODEX_MODELS]
    }

    if (selectedModels.value.length === 0 || !selectedModels.value.some(m => availableModels.value.includes(m))) {
      const preferred = availableModels.value.find(m => m === 'gpt-6-astra' || m === 'gpt-6.1-sol')
      selectedModels.value = preferred ? [preferred] : [availableModels.value[0]]
    }
  }
  finally {
    loadingModels.value = false
  }
}

const copyText = useCopyText()

function copyTextContent(val?: string, successMsg = '已复制') {
  if (!val)
    return
  void copyText(val, {
    successText: successMsg,
    emptyErrorText: '内容为空',
  })
}

function loadRecordIntoView(rec: AccountDiagnosticRecord) {
  activeRecord.value = rec
  entries.value = rec.items.map(item => ({
    model: item.model,
    status: item.status,
    result: {
      model: item.model,
      status: item.status === 'degraded' || item.status === 'uncertain' || item.status === 'failed' || item.status === 'skipped' ? item.status : 'normal',
      predicted_model: item.predicted_model,
      probability: item.probability,
      reason: item.reason,
      error_message: item.error_message,
      http_status: item.http_status,
      prompt: item.prompt,
      response: item.response,
    },
    expanded: true,
  }))
}

async function startDiagnostic() {
  if (!props.account || selectedModels.value.length === 0)
    return
  stage.value = 'results'
  activeRecord.value = null

  if (props.account.status === 'quota_exhausted') {
    entries.value = selectedModels.value.map(m => ({
      model: m,
      status: 'skipped',
      result: {
        model: m,
        status: 'skipped',
        reason: 'quota_exhausted',
        error_message: t('accounts.diagnostic.singleModal.quotaExhaustedSkipped'),
      },
      expanded: true,
    }))
    return
  }

  diagnosing.value = true

  entries.value = selectedModels.value.map(m => ({
    model: m,
    status: 'pending',
    expanded: true,
  }))

  abortController = new AbortController()
  const resultsItems: DiagnosticItemDetail[] = []

  try {
    for (const entry of entries.value) {
      if (abortController.signal.aborted)
        break
      entry.status = 'running'

      try {
        const resp = await runCodexDiagnostic(props.account.id, [entry.model], abortController.signal)
        const diag = resp.items?.find(it => it.model === entry.model)
        if (diag) {
          entry.result = diag
          entry.status = diag.status
          resultsItems.push({
            model: diag.model,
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
          entry.status = 'failed'
          entry.result = {
            model: entry.model,
            status: 'failed',
            reason: 'missing_result',
            error_message: '未获取到诊断结果',
          }
          resultsItems.push({
            model: entry.model,
            status: 'failed',
            reason: 'missing_result',
            error_message: '未获取到诊断结果',
          })
        }
      }
      catch (err: any) {
        if (abortController.signal.aborted) {
          entry.status = 'stopped'
          break
        }
        entry.status = 'failed'
        entry.result = {
          model: entry.model,
          status: 'failed',
          reason: 'request_error',
          error_message: err?.message || '请求异常',
        }
        resultsItems.push({
          model: entry.model,
          status: 'failed',
          reason: 'request_error',
          error_message: err?.message || '请求异常',
        })
      }
    }

    if (!abortController.signal.aborted && resultsItems.length > 0) {
      if (resultsItems.every(it => it.status === 'skipped')) {
        return
      }
      let verdict: AccountDiagnosticRecord['verdict'] = 'normal'
      if (resultsItems.some(it => it.status === 'degraded')) {
        verdict = 'degraded'
      }
      else if (resultsItems.some(it => it.status === 'uncertain')) {
        verdict = 'uncertain'
      }
      else if (resultsItems.every(it => it.status === 'normal')) {
        verdict = 'normal'
      }
      else {
        verdict = 'failed'
      }

      const newRecord: AccountDiagnosticRecord = {
        accountId: props.account.id,
        verdict,
        checkedAt: new Date().toISOString(),
        items: resultsItems,
      }
      saveRecord(newRecord)
      activeRecord.value = newRecord
    }
  }
  finally {
    diagnosing.value = false
    abortController = null
  }
}

function cancelDiagnostic() {
  if (abortController) {
    abortController.abort()
    abortController = null
  }
  diagnosing.value = false
  for (const e of entries.value) {
    if (e.status === 'running' || e.status === 'pending') {
      e.status = 'stopped'
    }
  }
}

function barToneClass(verdict?: string) {
  switch (verdict) {
    case 'normal':
      return 'bg-emerald-500 hover:bg-emerald-600'
    case 'degraded':
      return 'bg-red-500 hover:bg-red-600'
    case 'uncertain':
    default:
      return 'bg-amber-500 hover:bg-amber-600'
  }
}

function statusBadgeClass(status: string) {
  switch (status) {
    case 'normal':
      return 'bg-emerald-50 text-emerald-700 border-emerald-200 dark:bg-emerald-950/40 dark:text-emerald-300 dark:border-emerald-800'
    case 'degraded':
      return 'bg-red-50 text-red-700 border-red-200 dark:bg-red-950/40 dark:text-red-300 dark:border-red-800'
    case 'running':
      return 'bg-z-primary-container text-z-primary-on-container border-z-primary-border'
    case 'pending':
    case 'skipped':
    case 'stopped':
    case 'not_run':
      return 'bg-z-fill-tertiary text-z-text-secondary border-z-border'
    case 'uncertain':
    case 'failed':
    default:
      return 'bg-amber-50 text-amber-700 border-amber-200 dark:bg-amber-950/40 dark:text-amber-300 dark:border-amber-800'
  }
}
</script>

<template>
  <ZDialog
    v-model="open"
    :title="t('accounts.diagnostic.singleModal.title')"
    :description="account?.name ? `${account.name} · ${account.provider}` : undefined"
    width="54rem"
  >
    <!-- 头部阶段切换 -->
    <div class="mb-4 flex items-center justify-between border-b border-z-border pb-3">
      <div class="flex items-center gap-2 text-xs">
        <button
          type="button"
          class="rounded px-2.5 py-1 font-medium transition focus:outline-none focus-visible:ring-2 focus-visible:ring-z-control-outline"
          :class="stage === 'setup' ? 'bg-z-primary text-z-text-light-solid' : 'text-z-text-secondary hover:bg-z-bg-text-hover hover:text-z-text'"
          :disabled="diagnosing"
          @click="stage = 'setup'"
        >
          1 · {{ t('accounts.diagnostic.singleModal.settings') }}
        </button>
        <span class="text-z-text-quaternary">/</span>
        <button
          type="button"
          class="rounded px-2.5 py-1 font-medium transition focus:outline-none focus-visible:ring-2 focus-visible:ring-z-control-outline"
          :class="stage === 'results' ? 'bg-z-primary text-z-text-light-solid' : 'text-z-text-secondary hover:bg-z-bg-text-hover hover:text-z-text'"
          :disabled="entries.length === 0"
          @click="stage = 'results'"
        >
          2 · {{ t('accounts.diagnostic.singleModal.results') }}
        </button>
      </div>

      <span v-if="account" class="text-xs font-mono text-z-text-tertiary">
        ID: {{ account.id }}
      </span>
    </div>

    <!-- 阶段 1: 设置与模型选择 -->
    <div v-if="stage === 'setup'" class="grid gap-6 md:grid-cols-[220px_minmax(0,1fr)]">
      <div class="flex flex-col gap-3 rounded-lg border border-z-border bg-z-fill-quaternary p-3.5 text-xs text-z-text-secondary">
        <div class="flex items-center gap-1.5 font-semibold text-z-text">
          <Info class="size-4 text-z-primary" />
          {{ t('accounts.diagnostic.singleModal.settings') }}
        </div>
        <p class="leading-relaxed">
          {{ t('accounts.diagnostic.singleModal.nativeHint') }}
        </p>
        <p class="leading-relaxed text-z-text-tertiary">
          {{ t('accounts.diagnostic.singleModal.modelHint') }}
        </p>
      </div>

      <div>
        <div class="mb-2 flex items-center justify-between">
          <span class="text-xs font-semibold text-z-text">
            {{ t('accounts.diagnostic.singleModal.chooseModels') }}
          </span>
          <div class="flex items-center gap-2.5">
            <button
              type="button"
              class="inline-flex items-center gap-1 text-xs text-z-link hover:underline disabled:opacity-40"
              :disabled="loadingModels || diagnosing"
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
          :disabled="diagnosing || loadingModels"
        />
      </div>
    </div>

    <!-- 阶段 2: 结果展示与历史看板 -->
    <div v-else-if="stage === 'results'" class="flex flex-col gap-4">
      <!-- 历史检测看板（保留最近 100 次 Bar Flow） -->
      <div v-if="historyRecords.length > 0" class="rounded-lg border border-z-border bg-z-fill-quaternary p-3">
        <div class="flex flex-wrap items-center justify-between gap-2 border-b border-z-border-secondary pb-2 text-xs">
          <div class="flex items-center gap-2">
            <BarChart2 class="size-3.5 text-z-primary" />
            <span class="font-semibold text-z-text">{{ t('accounts.diagnostic.singleModal.historyDiagram') }}</span>
            <span class="text-[11px] text-z-text-tertiary">({{ t('accounts.diagnostic.singleModal.historyRecent100', { count: historyRecords.length }) }})</span>
          </div>

          <div class="flex items-center gap-3 text-xs">
            <span class="text-emerald-600 dark:text-emerald-400 font-medium">{{ t('accounts.diagnostic.singleModal.normalCount', { count: countNormal }) }}</span>
            <span class="text-red-600 dark:text-red-400 font-medium">{{ t('accounts.diagnostic.singleModal.degradedCount', { count: countDegraded }) }}</span>
            <span class="text-amber-600 dark:text-amber-400 font-medium">{{ t('accounts.diagnostic.singleModal.abnormalCount', { count: countAbnormal }) }}</span>
          </div>
        </div>

        <!-- 柱条序列 -->
        <div class="mt-2.5">
          <div class="mb-1.5 flex items-center justify-between text-[11px] text-z-text-secondary">
            <span>{{ t('accounts.diagnostic.singleModal.clickBarHint') }}</span>
            <div v-if="activeRecord" class="flex items-center gap-1.5 font-mono">
              <span>{{ new Date(activeRecord.checkedAt).toLocaleTimeString() }}</span>
              <span
                class="rounded px-1.5 py-0.2 text-[10px] font-semibold uppercase"
                :class="statusBadgeClass(activeRecord.verdict)"
              >
                {{ t(`accounts.diagnostic.verdict.${activeRecord.verdict}`) }}
              </span>
            </div>
          </div>

          <div class="flex items-end gap-1 overflow-x-auto py-1">
            <button
              v-for="(rec, idx) in historyRecords"
              :key="rec.checkedAt + idx"
              type="button"
              class="group relative inline-flex shrink-0 flex-col items-center focus:outline-none"
              @click="loadRecordIntoView(rec)"
            >
              <span
                class="inline-block h-6 w-2 rounded-xs shadow-xs transition duration-150 group-hover:scale-125"
                :class="[
                  barToneClass(rec.verdict),
                  activeRecord?.checkedAt === rec.checkedAt ? 'ring-2 ring-z-primary ring-offset-1 scale-110' : '',
                ]"
              />
            </button>
          </div>
        </div>
      </div>

      <!-- 进度条 -->
      <div v-if="diagnosing" class="flex flex-col gap-1.5">
        <div class="flex items-center justify-between text-xs">
          <span class="text-z-primary-text font-medium animate-pulse">
            {{ currentRunningModel ? `正在检测 ${currentRunningModel}…` : t('accounts.diagnostic.singleModal.runningTitle') }}
          </span>
          <span class="font-mono text-z-text-tertiary">
            {{ completedCount }} / {{ entries.length }}
          </span>
        </div>
        <div class="h-1.5 w-full overflow-hidden rounded-full bg-z-fill-tertiary">
          <div
            class="h-full bg-z-primary transition-all duration-300"
            :style="{ width: `${entries.length > 0 ? (completedCount / entries.length) * 100 : 0}%` }"
          />
        </div>
      </div>

      <!-- 结果明细列表 -->
      <div v-if="entries.length > 0" class="max-h-[30rem] overflow-y-auto space-y-2 pr-1">
        <div
          v-for="entry in entries"
          :key="entry.model"
          class="rounded-lg border border-z-border bg-z-bg-container p-3 transition"
        >
          <div class="flex items-center justify-between gap-2">
            <div class="flex items-center gap-2 min-w-0">
              <CheckCircle2 v-if="entry.status === 'normal'" class="size-4 shrink-0 text-emerald-600 dark:text-emerald-400" />
              <AlertCircle v-else-if="entry.status === 'degraded'" class="size-4 shrink-0 text-red-600 dark:text-red-400" />
              <AlertTriangle v-else-if="entry.status === 'uncertain' || entry.status === 'failed'" class="size-4 shrink-0 text-amber-600 dark:text-amber-400" />
              <RotateCcw v-else-if="entry.status === 'running'" class="size-4 shrink-0 text-z-primary animate-spin" />
              <XCircle v-else class="size-4 shrink-0 text-z-text-tertiary" />

              <span class="font-mono text-xs font-semibold text-z-text truncate">
                {{ entry.model }}
              </span>
            </div>

            <div class="flex items-center gap-2">
              <span
                class="rounded px-2 py-0.5 text-[11px] font-medium border"
                :class="statusBadgeClass(entry.status)"
              >
                {{ t(`accounts.diagnostic.status.${entry.status}`) }}
              </span>

              <button
                v-if="entry.result"
                type="button"
                class="text-z-text-tertiary hover:text-z-text p-0.5"
                @click="entry.expanded = !entry.expanded"
              >
                <ChevronDown class="size-4 transition-transform" :class="entry.expanded ? 'rotate-180' : ''" />
              </button>
            </div>
          </div>

          <!-- 展开详情面板 -->
          <div
            v-if="entry.result && entry.expanded"
            class="mt-2.5 grid gap-2 border-t border-z-border-secondary pt-2.5 text-xs text-z-text-secondary sm:grid-cols-2"
          >
            <div v-if="entry.result.predicted_model">
              <span class="text-z-text-tertiary">{{ t('accounts.diagnostic.singleModal.prediction') }}:</span>
              <span class="ml-1.5 font-mono text-z-text">{{ entry.result.predicted_model }}</span>
            </div>
            <div v-if="entry.result.probability != null">
              <span class="text-z-text-tertiary">{{ t('accounts.diagnostic.singleModal.probability') }}:</span>
              <span class="ml-1.5 font-mono font-medium text-z-text">{{ (entry.result.probability * 100).toFixed(1) }}%</span>
            </div>
            <div v-if="entry.result.reason" class="sm:col-span-2">
              <span class="text-z-text-tertiary">{{ t('accounts.diagnostic.singleModal.reason') }}:</span>
              <p class="mt-0.5 font-mono text-[11px] text-z-text leading-relaxed break-words">
                {{ entry.result.reason }}
              </p>
            </div>
            <div v-if="entry.result.error_message" class="sm:col-span-2">
              <span class="text-z-text-tertiary">{{ t('accounts.diagnostic.singleModal.errorMessage') }}:</span>
              <p class="mt-0.5 rounded bg-amber-50 p-2 font-mono text-[11px] text-amber-700 dark:bg-amber-950/30 dark:text-amber-300 leading-relaxed break-all">
                {{ entry.result.error_message }}
              </p>
            </div>
            <div v-if="entry.result.http_status" class="sm:col-span-2">
              <span class="text-z-text-tertiary">{{ t('accounts.diagnostic.singleModal.httpStatus') }}:</span>
              <span class="ml-1.5 font-mono text-z-text">HTTP {{ entry.result.http_status }}</span>
            </div>

            <!-- 详细输入 Prompt -->
            <div v-if="entry.result.prompt" class="sm:col-span-2 mt-1">
              <div class="flex items-center justify-between mb-1">
                <span class="text-z-text-tertiary font-medium">输入内容 (Prompt)</span>
                <button
                  type="button"
                  class="inline-flex items-center gap-1 text-[11px] text-z-link hover:underline"
                  @click="copyTextContent(entry.result.prompt, '输入内容已复制')"
                >
                  <Copy class="size-3" />
                  <span>复制</span>
                </button>
              </div>
              <pre class="rounded border border-z-border bg-z-fill-quaternary p-2 font-mono text-[11px] text-z-text leading-relaxed whitespace-pre-wrap break-all max-h-36 overflow-y-auto select-text">{{ entry.result.prompt }}</pre>
            </div>

            <!-- 详细输出 Response -->
            <div v-if="entry.result.response || entry.result.error_message" class="sm:col-span-2 mt-1">
              <div class="flex items-center justify-between mb-1">
                <span class="text-z-text-tertiary font-medium">模型输出 (Response)</span>
                <button
                  v-if="entry.result.response"
                  type="button"
                  class="inline-flex items-center gap-1 text-[11px] text-z-link hover:underline"
                  @click="copyTextContent(entry.result.response, '输出内容已复制')"
                >
                  <Copy class="size-3" />
                  <span>复制</span>
                </button>
              </div>
              <pre
                v-if="entry.result.response"
                class="rounded border border-z-border bg-z-fill-quaternary p-2 font-mono text-[11px] text-z-text leading-relaxed whitespace-pre-wrap break-all max-h-48 overflow-y-auto select-text"
              >{{ entry.result.response }}</pre>
              <div v-else class="text-[11px] text-z-text-quaternary italic py-1">
                (无输出内容)
              </div>
            </div>
          </div>
        </div>
      </div>

      <div v-else class="flex flex-col items-center justify-center rounded-lg border border-dashed border-z-border bg-z-fill-quaternary px-4 py-12 text-center">
        <Info class="mb-2 size-8 text-z-text-quaternary" />
        <p class="m-0 text-sm font-medium text-z-text-secondary">暂无检测结果</p>
        <p class="mt-1 text-xs text-z-text-tertiary">请返回检测设置并选择模型后开始检测</p>
      </div>
    </div>

    <template #footer>
      <div class="flex w-full items-center justify-between">
        <span class="text-xs text-z-text-tertiary">
          {{ stage === 'setup' ? t('accounts.diagnostic.singleModal.modelHint') : '' }}
        </span>

        <div class="flex items-center gap-2">
          <template v-if="stage === 'setup'">
            <ZButton
              v-if="entries.length > 0"
              @click="stage = 'results'"
            >
              {{ t('accounts.diagnostic.singleModal.viewResults') }}
            </ZButton>
            <ZButton
              type="primary"
              :disabled="selectedModels.length === 0"
              @click="startDiagnostic"
            >
              <Sparkles class="size-3.5" />
              {{ t('accounts.diagnostic.singleModal.start', { count: selectedModels.length }) }}
              <ArrowRight class="size-3.5" />
            </ZButton>
          </template>

          <template v-else-if="diagnosing">
            <ZButton type="danger" variant="plain" @click="cancelDiagnostic">
              {{ t('accounts.diagnostic.singleModal.cancel') }}
            </ZButton>
          </template>

          <template v-else>
            <ZButton @click="stage = 'setup'">
              <ArrowLeft class="size-3.5" />
              {{ t('accounts.diagnostic.singleModal.retest') }}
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
