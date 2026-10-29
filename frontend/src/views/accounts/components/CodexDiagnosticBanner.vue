<script setup lang="ts">
import { ZButton } from '@codex-proxy/ui'
import { AlertCircle, AlertTriangle, CheckCircle2, Clock, Play, Settings, Sparkles, Square } from '@lucide/vue'
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useCodexDiagnosticStore } from '@/composables/useCodexDiagnosticStore'
import { notification as ZNotification } from '@/utils/notification'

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
  stopSchedule,
} = useCodexDiagnosticStore()

const globalCountdown = computed(() => getGlobalCountdown())
const nextRunTime = computed(() => getGlobalNextRunTimeText())
const isStoppingSchedule = ref(false)

async function handleStopSchedule() {
  if (isStoppingSchedule.value)
    return
  isStoppingSchedule.value = true
  try {
    await stopSchedule()
    ZNotification.success({
      message: t('accounts.diagnostic.banner.stopSuccess'),
    })
  }
  catch (err: any) {
    ZNotification.error({
      message: err?.message || '停止定时任务失败',
    })
  }
  finally {
    isStoppingSchedule.value = false
  }
}

const statusVisuals = computed(() => {
  if (!scheduleConfig.value.enabled) {
    return {
      iconWrapper: 'bg-cp-surface-tertiary text-cp-text-tertiary',
      badge: 'bg-cp-surface-tertiary text-cp-text-quaternary',
      dot: 'bg-cp-text-quaternary',
    }
  }

  // 调度开启时，根据上一轮检测结果展示指示器色彩
  const summary = lastBatchSummary.value
  if (summary) {
    if (summary.degraded > 0) {
      return {
        iconWrapper: 'bg-red-50 text-red-600 dark:bg-red-950/40 dark:text-red-400',
        badge: 'bg-red-50 text-red-700 dark:bg-red-950/50 dark:text-red-300',
        dot: 'bg-red-500 animate-pulse',
      }
    }
    if (summary.failed > 0 || summary.uncertain > 0) {
      return {
        iconWrapper: 'bg-amber-50 text-amber-600 dark:bg-amber-950/40 dark:text-amber-400',
        badge: 'bg-amber-50 text-amber-700 dark:bg-amber-950/50 dark:text-amber-300',
        dot: 'bg-amber-500 animate-pulse',
      }
    }
  }

  return {
    iconWrapper: 'bg-emerald-50 text-emerald-600 dark:bg-emerald-950/40 dark:text-emerald-400',
    badge: 'bg-emerald-50 text-emerald-700 dark:bg-emerald-950/50 dark:text-emerald-300',
    dot: 'bg-emerald-500 animate-pulse',
  }
})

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
  <div class="mb-4 rounded-xl border border-cp-border bg-cp-surface p-3.5 shadow-xs transition">
    <div class="flex flex-col gap-3 lg:flex-row lg:items-center lg:justify-between">
      <!-- 左侧：调度状态与倒计时 -->
      <div class="flex flex-wrap items-center gap-3 min-w-0">
        <div class="flex items-center gap-2">
          <span
            class="flex size-7 shrink-0 items-center justify-center rounded-lg"
            :class="statusVisuals.iconWrapper"
          >
            <Sparkles class="size-4" />
          </span>
          <div>
            <div class="flex items-center gap-2">
              <span class="text-xs font-semibold text-cp-text-primary">
                {{ t('accounts.diagnostic.banner.title') }}
              </span>
              <span
                class="inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[10px] font-medium"
                :class="statusVisuals.badge"
              >
                <span
                  class="size-1.5 rounded-full"
                  :class="statusVisuals.dot"
                />
                {{ scheduleConfig.enabled ? t('accounts.diagnostic.banner.enabled') : t('accounts.diagnostic.banner.disabled') }}
              </span>
            </div>

            <!-- 下次检测与倒计时文本 -->
            <div v-if="scheduleConfig.enabled" class="mt-0.5 flex items-center gap-2 text-[11px] font-mono text-cp-text-secondary">
              <span v-if="isExecutingScheduledCheck" class="text-cp-primary animate-pulse font-medium">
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
          class="flex items-center gap-1.5 rounded-lg border border-cp-border bg-cp-surface-secondary/50 px-2.5 py-1 text-xs transition hover:bg-cp-hover focus:outline-none"
          @click="emit('openResults')"
        >
          <span class="text-cp-text-secondary font-medium">
            {{ t('accounts.diagnostic.banner.lastResult') }}
            <span v-if="lastBatchSummary.checked_at" class="font-mono text-[11px] opacity-75">
              ({{ formatTime(lastBatchSummary.checked_at) }})
            </span>:
          </span>

          <AlertCircle
            v-if="lastBatchSummary.degraded > 0"
            class="size-3.5 text-red-600 dark:text-red-400 shrink-0"
          />
          <AlertTriangle
            v-else-if="lastBatchSummary.uncertain > 0 || lastBatchSummary.failed > 0"
            class="size-3.5 text-amber-600 dark:text-amber-400 shrink-0"
          />
          <CheckCircle2
            v-else
            class="size-3.5 text-emerald-600 dark:text-emerald-400 shrink-0"
          />

          <span
            v-if="lastBatchSummary.degraded > 0"
            class="font-semibold text-red-600 dark:text-red-400"
          >
            {{ t('accounts.diagnostic.banner.summaryDegraded', { count: lastBatchSummary.degraded }) }}
          </span>

          <span
            v-if="lastBatchSummary.normal > 0"
            class="font-medium text-emerald-600 dark:text-emerald-400"
          >
            <template v-if="lastBatchSummary.degraded > 0">· </template>
            {{ t('accounts.diagnostic.banner.summaryNormal', { count: lastBatchSummary.normal }) }}
          </span>

          <span
            v-if="lastBatchSummary.uncertain > 0 || lastBatchSummary.failed > 0"
            class="font-medium text-amber-600 dark:text-amber-400"
          >
            <template v-if="lastBatchSummary.degraded > 0 || lastBatchSummary.normal > 0">· </template>
            {{ t('accounts.diagnostic.banner.summaryAbnormal', { count: lastBatchSummary.uncertain + lastBatchSummary.failed }) }}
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
        <ZButton
          v-if="scheduleConfig.enabled"
          size="small"
          type="danger"
          variant="plain"
          :loading="isStoppingSchedule"
          @click="handleStopSchedule"
        >
          <Square class="size-3.5" />
          {{ t('accounts.diagnostic.banner.stopSchedule') }}
        </ZButton>

        <ZButton size="small" type="default" variant="solid" @click="emit('runAll')">
          <Play class="size-3.5 text-cp-primary" />
          {{ t('accounts.diagnostic.banner.runNow') }}
        </ZButton>

        <ZButton size="small" type="default" variant="solid" @click="emit('openSchedule')">
          <Settings class="size-3.5 text-cp-text-secondary" />
          {{ t('accounts.diagnostic.banner.configure') }}
        </ZButton>
      </div>
    </div>
  </div>
</template>
