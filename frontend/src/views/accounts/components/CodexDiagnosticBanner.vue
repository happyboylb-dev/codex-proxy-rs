<script setup lang="ts">
import { ZButton } from '@codex-proxy/ui'
import { AlertCircle, CheckCircle2, Clock, Play, Settings, Sparkles } from '@lucide/vue'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useCodexDiagnosticStore } from '@/composables/useCodexDiagnosticStore'

const emit = defineEmits<{
  openSchedule: []
  openResults: []
  openSwitchLogs: []
  runAll: []
}>()

const { t } = useI18n({ useScope: 'global' })
const {
  scheduleConfig,
  lastBatchSummary,
  switchLogs,
  isExecutingScheduledCheck,
  getGlobalCountdown,
  getGlobalNextRunTimeText,
} = useCodexDiagnosticStore()

const globalCountdown = computed(() => getGlobalCountdown())
const nextRunTime = computed(() => getGlobalNextRunTimeText())

function formatTime(isoStr?: string) {
  if (!isoStr)
    return ''
  const d = new Date(isoStr)
  if (Number.isNaN(d.getTime()))
    return ''
  return d.toLocaleTimeString()
}
</script>

<template>
  <div class="mb-4 rounded-xl border border-z-border bg-z-bg-container p-3.5 shadow-xs transition">
    <div class="flex flex-col gap-3 lg:flex-row lg:items-center lg:justify-between">
      <!-- 左侧：调度状态与倒计时 -->
      <div class="flex flex-wrap items-center gap-3 min-w-0">
        <div class="flex items-center gap-2">
          <span
            class="flex size-7 shrink-0 items-center justify-center rounded-lg"
            :class="scheduleConfig.enabled ? 'bg-emerald-50 text-emerald-600 dark:bg-emerald-950/40 dark:text-emerald-400' : 'bg-z-fill-tertiary text-z-text-tertiary'"
          >
            <Sparkles class="size-4" />
          </span>
          <div>
            <div class="flex items-center gap-2">
              <span class="text-xs font-semibold text-z-text">
                {{ t('accounts.diagnostic.banner.title') }}
              </span>
              <span
                class="inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[10px] font-medium"
                :class="scheduleConfig.enabled
                  ? 'bg-emerald-50 text-emerald-700 dark:bg-emerald-950/50 dark:text-emerald-300'
                  : 'bg-z-fill-tertiary text-z-text-quaternary'"
              >
                <span
                  class="size-1.5 rounded-full"
                  :class="scheduleConfig.enabled ? 'bg-emerald-500 animate-pulse' : 'bg-z-text-quaternary'"
                />
                {{ scheduleConfig.enabled ? t('accounts.diagnostic.banner.enabled') : t('accounts.diagnostic.banner.disabled') }}
              </span>
            </div>

            <!-- 下次检测与倒计时文本 -->
            <div v-if="scheduleConfig.enabled" class="mt-0.5 flex items-center gap-2 text-[11px] font-mono text-z-text-secondary">
              <span v-if="isExecutingScheduledCheck" class="text-z-primary-text animate-pulse font-medium">
                {{ t('accounts.diagnostic.banner.running') }}
              </span>
              <template v-else-if="nextRunTime">
                <span>{{ t('accounts.diagnostic.banner.nextRun', { time: nextRunTime }) }}</span>
                <span v-if="globalCountdown" class="text-emerald-600 dark:text-emerald-400">
                  ({{ t('accounts.diagnostic.banner.countdown', { countdown: globalCountdown }) }})
                </span>
              </template>
            </div>
          </div>
        </div>

        <!-- 上次检测结果摘要胶囊 -->
        <button
          v-if="lastBatchSummary"
          type="button"
          class="flex flex-wrap items-center gap-2 rounded-lg border border-z-border bg-z-fill-quaternary px-2.5 py-1 text-xs transition hover:bg-z-bg-text-hover focus:outline-none"
          @click="emit('openResults')"
        >
          <span class="text-z-text-secondary font-medium">
            {{ t('accounts.diagnostic.banner.lastResult') }}
            <span v-if="lastBatchSummary.checked_at" class="font-mono text-[11px] opacity-75">
              ({{ formatTime(lastBatchSummary.checked_at) }})
            </span>:
          </span>

          <span v-if="lastBatchSummary.degraded > 0" class="flex items-center gap-1 font-semibold text-red-600 dark:text-red-400">
            <AlertCircle class="size-3.5" />
            {{ t('accounts.diagnostic.banner.summaryDegraded', { count: lastBatchSummary.degraded }) }}
          </span>

          <span class="flex items-center gap-1 font-medium text-emerald-600 dark:text-emerald-400">
            <span v-if="lastBatchSummary.degraded > 0" aria-hidden="true">·</span>
            <CheckCircle2 v-else class="size-3.5" />
            {{ t('accounts.diagnostic.banner.summaryNormal', { count: lastBatchSummary.normal }) }}
          </span>

          <span v-if="lastBatchSummary.uncertain > 0 || lastBatchSummary.failed > 0" class="text-amber-600 dark:text-amber-400 font-medium">
            · {{ t('accounts.diagnostic.banner.summaryAbnormal', { count: lastBatchSummary.uncertain + lastBatchSummary.failed }) }}
          </span>

          <span v-if="lastBatchSummary.untested > 0" class="text-z-text-tertiary font-medium">
            · {{ t('accounts.diagnostic.banner.summaryUntested', { count: lastBatchSummary.untested }) }}
          </span>
        </button>

        <!-- 自动流转记录入口 -->
        <button
          v-if="switchLogs.length > 0 || scheduleConfig.autoSwitchGroup"
          type="button"
          class="flex items-center gap-1.5 rounded-lg border border-purple-200 bg-purple-50/50 px-2.5 py-1 text-xs font-medium text-purple-700 hover:bg-purple-100/70 dark:border-purple-800 dark:bg-purple-950/20 dark:text-purple-300 transition focus:outline-none"
          @click="emit('openSwitchLogs')"
        >
          <Clock class="size-3.5" />
          <span>{{ t('accounts.diagnostic.banner.switchLogsCount', { count: switchLogs.length }) }}</span>
        </button>
      </div>

      <!-- 右侧：操作按钮 -->
      <div class="flex items-center gap-2 self-end lg:self-center">
        <ZButton size="small" type="default" variant="solid" @click="emit('runAll')">
          <Play class="size-3.5 text-z-primary" />
          {{ t('accounts.diagnostic.banner.runNow') }}
        </ZButton>

        <ZButton size="small" type="default" variant="solid" @click="emit('openSchedule')">
          <Settings class="size-3.5 text-z-text-secondary" />
          {{ t('accounts.diagnostic.banner.configure') }}
        </ZButton>
      </div>
    </div>
  </div>
</template>
