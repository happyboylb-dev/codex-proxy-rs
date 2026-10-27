<script setup lang="ts">
import type { AccountRecentStats } from '@/api'

import { computed } from 'vue'
import { useI18n } from 'vue-i18n'

const props = defineProps<{
  stats?: AccountRecentStats
}>()

const { t } = useI18n({ useScope: 'global' })

function formatCount(value: number | undefined | null) {
  if (value == null) {
    return '0'
  }
  return new Intl.NumberFormat().format(value)
}

const hasErrors = computed(() => (props.stats?.errorCount ?? 0) > 0)
const errorDisplay = computed(() => formatCount(props.stats?.errorCount))
const requestDisplay = computed(() => formatCount(props.stats?.requestCount))
const tokenDisplay = computed(() => formatCount(props.stats?.totalTokens))
const avgFirstTokenMsDisplay = computed(() => {
  if (props.stats?.avgFirstTokenMs == null) {
    return '—'
  }
  return `${props.stats.avgFirstTokenMs}ms`
})
const cacheRateDisplay = computed(() => {
  if (!props.stats) {
    return '0%'
  }
  const pct = (props.stats.cacheRate * 100).toFixed(1).replace(/\.0$/, '')
  return `${pct}%`
})
</script>

<template>
  <div class="flex flex-col justify-center gap-0.5 font-mono text-cp-xs tabular-nums leading-tight whitespace-nowrap">
    <div class="flex items-center">
      <span class="text-cp-text-secondary">{{ t('accounts.recentStats.errorCount') }}：</span>
      <span :class="hasErrors ? 'font-semibold text-cp-danger' : 'text-cp-text'">{{ errorDisplay }}</span>
    </div>
    <div class="flex items-center">
      <span class="text-cp-text-secondary">{{ t('accounts.recentStats.requestCount') }}：</span>
      <span class="text-cp-text">{{ requestDisplay }}</span>
    </div>
    <div class="flex items-center">
      <span class="text-cp-text-secondary">{{ t('accounts.recentStats.tokens') }}：</span>
      <span class="text-cp-text">{{ tokenDisplay }}</span>
    </div>
    <div class="flex items-center">
      <span class="text-cp-text-secondary">{{ t('accounts.recentStats.avgFirstTokenMs') }}：</span>
      <span class="text-cp-text">{{ avgFirstTokenMsDisplay }}</span>
    </div>
    <div class="flex items-center">
      <span class="text-cp-text-secondary">{{ t('accounts.recentStats.cacheRate') }}：</span>
      <span class="text-cp-text">{{ cacheRateDisplay }}</span>
    </div>
  </div>
</template>
