<script setup lang="ts">
import type { Account, AccountQuotaWindow } from '@/api'

import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { groupedAccountQuotaWindows, visibleSummaryQuotaWindows } from '../constants'
import { recentlyUsedQuotaEntry } from './account-quota-summary-cell/presenter'
import { useStatusClock } from './account-status-badge/useStatusClock'

const props = defineProps<{
  account: Account
}>()

const { t, locale } = useI18n({ useScope: 'global' })
const now = useStatusClock()

const quotaWindows = computed(() => props.account.quota.windows)
const visibleQuotaWindows = computed(() => visibleSummaryQuotaWindows(quotaWindows.value))
const summaryEntries = computed(() => groupedAccountQuotaWindows(visibleQuotaWindows.value))
const recentUsageEntry = computed(() => recentlyUsedQuotaEntry(
  summaryEntries.value,
  props.account.usage.models,
))

function matchWindow(windows: AccountQuotaWindow[], targetSeconds: number) {
  return windows.find((candidate) => {
    if (typeof candidate.windowSeconds !== 'number')
      return false
    return Math.abs(candidate.windowSeconds - targetSeconds) <= targetSeconds * 0.05
  })
}

const window5h = computed(() => {
  const primaryWindows = recentUsageEntry.value?.windows ?? []
  return matchWindow(primaryWindows, 18_000) ?? matchWindow(quotaWindows.value, 18_000)
})

const window7d = computed(() => {
  const primaryWindows = recentUsageEntry.value?.windows ?? []
  return matchWindow(primaryWindows, 604_800) ?? matchWindow(quotaWindows.value, 604_800)
})

function formatRemainingTime(
  resetAt: string | null | undefined,
  resetAtDisplay: string | undefined,
  timestamp: number,
): string {
  const rawTarget = resetAt || (resetAtDisplay && resetAtDisplay !== '—'
    ? resetAtDisplay
    : null)
  if (!rawTarget)
    return '—'

  const normalized = rawTarget.includes('T')
    ? rawTarget
    : rawTarget.replace(' ', 'T')
  const targetTime = Date.parse(normalized)
  if (!Number.isFinite(targetTime))
    return '—'

  const diffSeconds = Math.floor((targetTime - timestamp) / 1000)
  const isEn = locale.value === 'en'

  if (diffSeconds <= 0)
    return isEn ? 'Reset' : '已重置'

  if (diffSeconds < 60)
    return '<1m'

  if (diffSeconds < 3600) {
    const minutes = Math.floor(diffSeconds / 60)
    return `${minutes}m`
  }

  if (diffSeconds < 86400) {
    const hours = Math.floor(diffSeconds / 3600)
    const minutes = Math.floor((diffSeconds % 3600) / 60)
    if (minutes === 0) {
      return `${hours}h`
    }
    return `${hours}h${minutes}m`
  }

  const days = Math.floor(diffSeconds / 86400)
  const hours = Math.floor((diffSeconds % 86400) / 3600)
  if (hours === 0) {
    return `${days}d`
  }
  return `${days}d${hours}h`
}

function getRemainingQuotaPercent(window: AccountQuotaWindow | undefined): string | null {
  if (!window)
    return null
  if (props.account.quota?.limitReached || window.limitReached)
    return '0%'
  if (typeof window.usedPercent === 'number') {
    const remaining = Math.max(0, 100 - window.usedPercent)
    const formatted = remaining.toFixed(1).replace(/\.0$/, '')
    return `${formatted}%`
  }
  return null
}

const remaining5hTime = computed(() =>
  formatRemainingTime(window5h.value?.resetAt, window5h.value?.resetAtDisplay, now.value.getTime()),
)

const remaining5hQuota = computed(() => getRemainingQuotaPercent(window5h.value))

const remaining7dTime = computed(() =>
  formatRemainingTime(window7d.value?.resetAt, window7d.value?.resetAtDisplay, now.value.getTime()),
)

const remaining7dQuota = computed(() => getRemainingQuotaPercent(window7d.value))
</script>

<template>
  <div v-if="window5h || window7d" class="flex flex-col justify-center gap-1 font-mono text-cp-xs tabular-nums leading-tight">
    <div
      v-if="window5h"
      class="flex min-w-0 items-center font-mono"
      :title="window5h?.resetAtDisplay && window5h.resetAtDisplay !== '—' ? t('accounts.quota.resets', { resetAtDisplay: window5h.resetAtDisplay }) : undefined"
    >
      <span class="shrink-0 font-bold text-cp-text-secondary">5h:</span>
      <span class="truncate font-medium text-cp-text">
        {{ remaining5hTime }}<template v-if="remaining5hQuota">({{ remaining5hQuota }})</template>
      </span>
    </div>
    <div
      v-if="window7d"
      class="flex min-w-0 items-center font-mono"
      :title="window7d?.resetAtDisplay && window7d.resetAtDisplay !== '—' ? t('accounts.quota.resets', { resetAtDisplay: window7d.resetAtDisplay }) : undefined"
    >
      <span class="shrink-0 font-bold text-cp-text-secondary">7d:</span>
      <span class="truncate font-medium text-cp-text">
        {{ remaining7dTime }}<template v-if="remaining7dQuota">({{ remaining7dQuota }})</template>
      </span>
    </div>
  </div>
  <div v-else class="text-cp-text-quaternary font-mono">
    —
  </div>
</template>
