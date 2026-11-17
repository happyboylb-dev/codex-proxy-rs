<script setup lang="ts">
import type { Account, getAccounts } from '@/api'

import { ZCard, ZMotionIcon } from '@codex-proxy/ui'
import { AlertTriangle, Gauge, ShieldCheck, Users, Zap } from '@lucide/vue'

import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { formatInteger } from '@/utils/format'

const props = defineProps<{
  summary: Awaited<ReturnType<typeof getAccounts>>['summary']
  accounts?: Account[]
}>()

const { t } = useI18n({ useScope: 'global' })

const overviewItems = computed(() => [
  {
    label: t('accounts.overview.totalAccounts'),
    value: formatInteger(props.summary.total),
    caption: t('accounts.overview.accountPoolSize'),
    tone: 'neutral',
    icon: Users,
  },
  {
    label: t('accounts.overview.availableAccounts'),
    value: formatInteger(props.summary.normal),
    caption: t('accounts.overview.availableHelp'),
    tone: 'success',
    icon: ShieldCheck,
  },
  {
    label: t('accounts.overview.quotaLimited'),
    value: formatInteger(props.summary.quotaPaused + (props.summary.quotaExhausted ?? 0) + (props.summary.rateLimited ?? 0)),
    caption: t('accounts.overview.waitingForQuota'),
    tone: 'warning',
    icon: Gauge,
  },
  {
    label: t('accounts.overview.pending'),
    value: formatInteger((props.summary.disabled ?? 0) + (props.summary.error ?? 0)),
    caption: t('accounts.overview.disabledError'),
    tone: 'danger',
    icon: AlertTriangle,
  },
])

function overviewIconClass(tone: string) {
  if (tone === 'success') {
    return 'bg-z-green-container text-z-green-on-container'
  }
  if (tone === 'warning') {
    return 'bg-z-orange-container text-z-orange-on-container'
  }
  if (tone === 'danger') {
    return 'bg-z-error-container text-z-error-on-container'
  }
  return 'bg-z-blue-container text-z-blue-on-container'
}

// 仅统计已启用的账号
const activeAccounts = computed(() => {
  return (props.accounts ?? []).filter(acc => acc.enabled)
})

function getWindowRemaining(account: Account, targetSeconds: number): number | null {
  const windows = account.quota?.windows ?? []
  const win = windows.find((w) => {
    if (typeof w.windowSeconds !== 'number')
      return false
    return Math.abs(w.windowSeconds - targetSeconds) <= targetSeconds * 0.05
  })
  if (!win)
    return null
  if (account.quota?.limitReached || win.limitReached)
    return 0
  if (typeof win.usedPercent === 'number') {
    return Math.max(0, 100 - win.usedPercent)
  }
  return null
}

const remaining5hTotal = computed(() => {
  if (activeAccounts.value.length === 0)
    return null
  let total = 0
  let hasValid = false
  for (const acc of activeAccounts.value) {
    const rem = getWindowRemaining(acc, 18_000)
    if (rem !== null) {
      total += rem
      hasValid = true
    }
  }
  return hasValid ? total : null
})

const remaining5hDisplay = computed(() => {
  if (remaining5hTotal.value === null)
    return '—'
  return `${remaining5hTotal.value.toFixed(1).replace(/\.0$/, '')}%`
})

const remaining7dTotal = computed(() => {
  if (activeAccounts.value.length === 0)
    return null
  let total = 0
  let hasValid = false
  for (const acc of activeAccounts.value) {
    const rem = getWindowRemaining(acc, 604_800)
    if (rem !== null) {
      total += rem
      hasValid = true
    }
  }
  return hasValid ? total : null
})

const remaining7dDisplay = computed(() => {
  if (remaining7dTotal.value === null)
    return '—'
  return `${remaining7dTotal.value.toFixed(1).replace(/\.0$/, '')}%`
})

const concurrencyStats = computed(() => {
  if (activeAccounts.value.length === 0) {
    return { used: 0, total: 0, hasUnlimited: false, hasData: false }
  }
  let used = 0
  let total = 0
  let hasUnlimited = false
  let hasData = false

  for (const acc of activeAccounts.value) {
    if (acc.capacity) {
      hasData = true
      if (typeof acc.capacity.usedSlots === 'number') {
        used += acc.capacity.usedSlots
      }
      if (typeof acc.capacity.totalSlots === 'number') {
        total += acc.capacity.totalSlots
      }
      else {
        hasUnlimited = true
      }
    }
  }

  return { used, total, hasUnlimited, hasData }
})

const concurrencyDisplay = computed(() => {
  if (!concurrencyStats.value.hasData)
    return '—'
  const { used, total, hasUnlimited } = concurrencyStats.value
  if (hasUnlimited) {
    return total > 0 ? `${used} / ${total}+` : `${used} / ∞`
  }
  return `${used} / ${total}`
})
</script>

<template>
  <div class="mt-5 grid shrink-0 grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-5">
    <!-- 配额余量与并发统计卡片（放在最前） -->
    <ZCard as="article" padding="compact">
      <div class="flex items-stretch justify-between gap-3">
        <div class="flex min-w-0 flex-1 flex-col justify-between">
          <p class="m-0 text-cp-sm leading-none font-heavy text-cp-text-secondary">
            {{ t('accounts.overview.quotaAndConcurrency') }}
          </p>

          <div class="my-1.5 flex min-w-0 flex-col gap-1 text-xs">
            <div class="flex items-center justify-between gap-2">
              <span class="text-cp-text-secondary text-[11px] truncate">
                {{ t('accounts.overview.fiveHourRemainingQuota') }}：
              </span>
              <strong class="font-mono text-xs font-bold text-cp-text tabular-nums shrink-0">
                {{ remaining5hDisplay }}
              </strong>
            </div>

            <div class="flex items-center justify-between gap-2">
              <span class="text-cp-text-secondary text-[11px] truncate">
                {{ t('accounts.overview.sevenDayRemainingQuota') }}：
              </span>
              <strong class="font-mono text-xs font-bold text-cp-text tabular-nums shrink-0">
                {{ remaining7dDisplay }}
              </strong>
            </div>

            <div class="flex items-center justify-between gap-2">
              <span class="text-cp-text-secondary text-[11px] truncate">
                {{ t('accounts.overview.totalConcurrency') }}：
              </span>
              <strong class="font-mono text-xs font-bold text-cp-text tabular-nums shrink-0">
                {{ concurrencyDisplay }}
              </strong>
            </div>
          </div>

          <p class="m-0 truncate text-[11px] leading-none font-emphasis text-cp-text-quaternary">
            {{ t('accounts.overview.activeAccountsOnly', { count: activeAccounts.length }) }}
          </p>
        </div>

        <ZMotionIcon
          class="inline-flex size-9 shrink-0 items-center justify-center self-start rounded-lg bg-cp-blue-container text-cp-blue-on-container"
        >
          <Zap class="size-4.5" />
        </ZMotionIcon>
      </div>
    </ZCard>

    <!-- 原有基础状态指标卡片 -->
    <ZCard v-for="item in overviewItems" :key="item.label" as="article" padding="compact">
      <div class="flex items-stretch justify-between gap-3">
        <div class="flex min-w-0 flex-col">
          <p class="m-0 text-z-sm leading-none font-heavy text-z-text-secondary">
            {{ item.label }}
          </p>
          <strong class="my-2 block font-mono text-[26px] leading-none font-extrabold text-z-text">
            {{ item.value }}
          </strong>
          <p class="m-0 truncate text-z-sm leading-none font-emphasis text-z-text-quaternary">
            {{ item.caption }}
          </p>
        </div>
        <ZMotionIcon
          class="inline-flex size-9 shrink-0 items-center justify-center self-start rounded-lg"
          :class="overviewIconClass(item.tone)"
        >
          <component :is="item.icon" class="size-4.5" />
        </ZMotionIcon>
      </div>
    </ZCard>
  </div>
</template>
