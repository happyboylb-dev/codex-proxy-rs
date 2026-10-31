<script setup lang="ts">
import type { Account } from '@/api'

import { computed } from 'vue'

import { useI18n } from 'vue-i18n'
import AccountUsageWindow from '@/components/account/account-usage-window/index.vue'
import { quotaWindowLabel, quotaWindowPresentation } from '@/components/account/account-usage-window/presenter'
import { groupedAccountQuotaWindows, usageWindowLabels, visibleSummaryQuotaWindows } from '../../constants'
import AccountCapacityIndicator from '../AccountCapacityIndicator.vue'
import AccountQuotaSummaryEntry from './Entry.vue'
import { recentlyUsedQuotaEntry, representativeQuotaWindow } from './presenter'

const props = defineProps<{
  account: Account
}>()

const emit = defineEmits<{ showConcurrency: [] }>()

const { t } = useI18n({ useScope: 'global' })

const quotaWindows = computed(() => props.account.quota.windows)
const visibleQuotaWindows = computed(() => visibleSummaryQuotaWindows(quotaWindows.value))
const summaryEntries = computed(() => groupedAccountQuotaWindows(visibleQuotaWindows.value))
const hasUsage = computed(() => (props.account.usage.requestCount ?? 0) > 0)
const recentUsageEntry = computed(() => recentlyUsedQuotaEntry(
  summaryEntries.value,
  props.account.usage.models,
))
const currentUsageWindow = computed(() => representativeQuotaWindow(recentUsageEntry.value))
const usageRateWindows = computed(() => {
  const windows = recentUsageEntry.value?.windows ?? []
  const targetPeriods = [
    {
      seconds: 18_000,
      label: t('accounts.quota.usageRateWindows.fiveHour'),
    },
    {
      seconds: 604_800,
      label: t('accounts.quota.usageRateWindows.sevenDay'),
    },
  ]
  const targeted = targetPeriods.flatMap((period) => {
    const window = windows.find((candidate) => {
      if (typeof candidate.windowSeconds !== 'number')
        return false
      return Math.abs(candidate.windowSeconds - period.seconds) <= period.seconds * 0.05
    })
    return window
      ? [
          { window, label: period.label },
        ]
      : []
  })
  if (targeted.length > 0)
    return targeted

  return currentUsageWindow.value
    ? [
        {
          window: currentUsageWindow.value,
          label: quotaWindowLabel(currentUsageWindow.value, false),
        },
      ]
    : []
})
const additionalEntryCount = computed(() => Math.max(summaryEntries.value.length - 1, 0))
</script>

<template>
  <div class="box-border grid min-h-16.5 w-full min-w-0 content-center gap-1.5 py-1.5">
    <template v-if="account.authenticationKind === 'api_key'">
      <span
        class="flex min-w-0 items-baseline gap-1 font-mono leading-none tabular-nums"
        :title="t('accounts.quota.localTokens')"
      >
        <strong class="truncate text-cp-xs font-heavy text-cp-text">{{ account.usage.totalTokensDisplay }}</strong>
        <span class="shrink-0 text-[9px] font-emphasis tracking-[0.02em] text-cp-text-quaternary">{{ t('common.units.tokens') }}</span>
      </span>
      <div class="grid min-w-0 gap-1.5">
        <div class="flex min-w-0 items-start justify-between gap-2 leading-3">
          <span class="truncate text-[10px] font-bold text-cp-text-quaternary">{{ usageWindowLabels[account.usage.windowKind] }}</span>
          <AccountCapacityIndicator :capacity="account.capacity" @show-details="emit('showConcurrency')" />
        </div>
        <div class="h-1 w-full rounded-full bg-cp-success" :title="t('accounts.quota.unavailableHelp')" aria-hidden="true" />
      </div>
    </template>
    <template v-else-if="summaryEntries.length > 0">
      <div
        v-if="hasUsage"
        class="flex min-w-0 items-baseline justify-between gap-2 leading-none"
      >
        <span
          class="flex min-w-0 items-baseline gap-1 font-mono tabular-nums"
          :title="t('accounts.quota.totalTokensFor', { windowLabelDisplay: usageWindowLabels[account.usage.windowKind] })"
        >
          <strong class="truncate text-cp-xs font-heavy text-cp-text">
            {{ account.usage.totalTokensDisplay }}
          </strong>
          <span class="shrink-0 text-[9px] font-emphasis tracking-[0.02em] text-cp-text-quaternary">
            {{ t('common.units.tokens') }}
          </span>
        </span>
        <span
          v-if="usageRateWindows.length > 0"
          class="grid shrink-0 justify-items-end gap-y-0.5 text-[9px] font-emphasis text-cp-text-quaternary"
          :title="t('accounts.quota.usageRateHelp')"
        >
          <span
            v-for="entry in usageRateWindows"
            :key="entry.window.key"
            class="flex items-baseline gap-1 whitespace-nowrap"
          >
            <span>{{ t('accounts.quota.usageRate') }}</span>
            <span class="text-cp-text-tertiary">{{ entry.label }}</span>
            <strong
              class="font-mono font-heavy tabular-nums"
              :class="quotaWindowPresentation(entry.window, '2px').percentTextClass"
            >
              {{ entry.window.usedPercentDisplay }}
            </strong>
            <span class="font-mono tabular-nums text-cp-text-secondary">
              {{ entry.window.estimatedTotalUsdDisplay }}
            </span>
          </span>
        </span>
      </div>

      <div v-if="recentUsageEntry" class="flex min-w-0 items-end gap-2">
        <!-- 共用列轨道为容量留位，进度条仍铺满整行，容量标记独立于额度弹层 -->
        <div class="grid min-w-0 flex-1 grid-cols-[minmax(0,1fr)_auto] gap-x-2">
          <AccountQuotaSummaryEntry
            class="col-span-full col-start-1 row-start-1"
            :label="recentUsageEntry.label"
            :windows="recentUsageEntry.windows"
            :show-percentage="false"
          />
          <AccountCapacityIndicator
            :capacity="account.capacity" class="z-1 col-start-2 row-start-1 self-start"
            @show-details="emit('showConcurrency')"
          />
        </div>
        <span
          v-if="additionalEntryCount > 0"
          class="grid h-5 min-w-5 shrink-0 place-items-center rounded-cp bg-cp-fill-quaternary px-1.5 font-mono text-[9px] font-heavy tabular-nums text-cp-text-tertiary"
          :title="t('accounts.quota.moreGroups', { count: additionalEntryCount })"
        >
          +{{ additionalEntryCount }}
        </span>
      </div>
    </template>
    <div v-else class="grid gap-1.5">
      <AccountCapacityIndicator class="justify-self-end" :capacity="account.capacity" @show-details="emit('showConcurrency')" />
      <AccountUsageWindow variant="compact" />
    </div>
  </div>
</template>
