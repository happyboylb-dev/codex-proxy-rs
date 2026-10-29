<script setup lang="ts">
import type { Account } from '@/api'
import type { HistorySlot } from '@/composables/useCodexDiagnosticStore'
import { AlertCircle, AlertTriangle, CheckCircle2, Clock, Sparkles } from '@lucide/vue'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useCodexDiagnosticStore } from '@/composables/useCodexDiagnosticStore'

const props = defineProps<{
  account: Account
}>()

const emit = defineEmits<{
  openDiagnostic: [account: Account, slot?: HistorySlot]
}>()

const { t } = useI18n({ useScope: 'global' })
const { getRecord, getRecentDiagnosticBars, getAccountCountdown } = useCodexDiagnosticStore()

const isEligible = computed(() => {
  return props.account.provider === 'openai'
})

const latestRecord = computed(() => {
  return getRecord(props.account.id)
})

const recentBars = computed(() => {
  return getRecentDiagnosticBars(props.account.id, 10)
})

const accountCountdown = computed(() => {
  return getAccountCountdown(props.account.id)
})

function formatShortTime(isoStr?: string) {
  if (!isoStr)
    return ''
  const d = new Date(isoStr)
  if (Number.isNaN(d.getTime()))
    return ''
  const hh = String(d.getHours()).padStart(2, '0')
  const mm = String(d.getMinutes()).padStart(2, '0')
  const ss = String(d.getSeconds()).padStart(2, '0')
  return `${hh}:${mm}:${ss}`
}

function barColorClass(slot: HistorySlot) {
  if (slot.isPlaceholder || !slot.record) {
    return 'bg-cp-surface-tertiary/70 opacity-30 cursor-default'
  }
  switch (slot.record.verdict) {
    case 'normal':
      return 'bg-emerald-500 hover:bg-emerald-600 dark:bg-emerald-400 cursor-pointer shadow-sm'
    case 'degraded':
      return 'bg-red-500 hover:bg-red-600 dark:bg-red-400 cursor-pointer shadow-sm'
    case 'uncertain':
    case 'failed':
      return 'bg-amber-500 hover:bg-amber-600 dark:bg-amber-400 cursor-pointer shadow-sm'
    default:
      return 'bg-amber-500 hover:bg-amber-600 dark:bg-amber-400 cursor-pointer shadow-sm'
  }
}

function barTooltip(slot: HistorySlot) {
  if (slot.isPlaceholder || !slot.record) {
    return t('accounts.diagnostic.cell.notTested')
  }
  const v = t(`accounts.diagnostic.verdict.${slot.record.verdict}`)
  const time = new Date(slot.record.checkedAt).toLocaleString()
  const models = slot.record.items.map(it => it.model).join(', ')
  return t('accounts.diagnostic.cell.tooltipDetail', { verdict: v, time, models })
}

function verdictToneBadgeClass(verdict?: string) {
  switch (verdict) {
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
</script>

<template>
  <div v-if="!isEligible" class="text-cp-text-quaternary">
    —
  </div>

  <div v-else class="flex flex-col gap-1.5 py-1">
    <!-- 最新判定状态标签与时间 -->
    <div class="flex items-center gap-1.5 flex-wrap">
      <template v-if="latestRecord">
        <button
          type="button"
          class="inline-flex items-center gap-1 rounded px-2 py-0.5 text-xs font-medium border transition hover:opacity-85 focus:outline-none"
          :class="verdictToneBadgeClass(latestRecord.verdict)"
          @click="emit('openDiagnostic', account)"
        >
          <CheckCircle2 v-if="latestRecord.verdict === 'normal'" class="size-3.5 text-emerald-600 dark:text-emerald-400" />
          <AlertCircle v-else-if="latestRecord.verdict === 'degraded'" class="size-3.5 text-red-600 dark:text-red-400" />
          <AlertTriangle v-else-if="latestRecord.verdict === 'uncertain' || latestRecord.verdict === 'failed'" class="size-3.5 text-amber-600 dark:text-amber-400" />
          <AlertTriangle v-else class="size-3.5 text-amber-600 dark:text-amber-400" />
          <span>{{ t(`accounts.diagnostic.verdict.${latestRecord.verdict}`) }}</span>
        </button>

        <span
          class="text-[11px] font-mono text-cp-text-tertiary"
          :title="latestRecord.checkedAt"
        >
          {{ formatShortTime(latestRecord.checkedAt) }}
        </span>
      </template>

      <template v-else>
        <button
          type="button"
          class="inline-flex items-center gap-1 text-xs font-medium text-cp-link hover:underline focus:outline-none"
          @click="emit('openDiagnostic', account)"
        >
          <Sparkles class="size-3.5" />
          <span>{{ t('accounts.diagnostic.cell.notTested') }}</span>
        </button>
      </template>
    </div>

    <!-- 调度倒计时指示 -->
    <div v-if="accountCountdown" class="flex items-center gap-1 text-[11px] font-mono text-emerald-600 dark:text-emerald-400">
      <Clock class="size-3 animate-pulse" />
      <span>{{ accountCountdown }}</span>
    </div>

    <!-- 近 10 次检测结果示意条 -->
    <div
      class="flex items-center gap-1 py-0.5"
      :title="t('accounts.diagnostic.cell.recent10Hint')"
    >
      <button
        v-for="slot in recentBars"
        :key="slot.index"
        type="button"
        class="inline-block h-4 w-1.5 rounded-xs transition-transform duration-150 focus:outline-none hover:scale-125"
        :class="barColorClass(slot)"
        :title="barTooltip(slot)"
        :disabled="slot.isPlaceholder"
        @click="emit('openDiagnostic', account, slot)"
      />
    </div>
  </div>
</template>
