<script setup lang="ts">
import type { ConnectionTestResultSnapshot, useAccountConnectionTest } from '../composables/useAccountConnectionTest'

import { ZButton, ZDialog, ZIconButton, ZSelect, ZTextarea } from '@codex-proxy/ui'

import { Check, Copy, RefreshCw, X } from '@lucide/vue'
import { useI18n } from 'vue-i18n'
import { useCopyText } from '@/composables/useCopyText'
import AccountStatusBadge from './account-status-badge/index.vue'
import AccountIdentityCell from './AccountIdentityCell.vue'

defineProps<{
  account: ConnectionTest['testingAccount']['value']
  status: ConnectionTest['connectionTestStatus']['value']
  model: string
  content: string
  logs: ConnectionTest['connectionTestLogs']['value']
  error: string
  startedAt: string
  finishedAt: string
  durationMs: number | null
  loadingModels: boolean
  refreshingModels: boolean
  modelOptions: ConnectionTest['connectionTestModelOptions']['value']
  statusView: ConnectionTest['connectionTestStatusView']['value']
  inputText: string
  batchAccounts: ConnectionTest['connectionTestBatchAccounts']['value']
  batchActiveAccountId: string
  batchResults: Record<string, ConnectionTestResultSnapshot>
  batchRunning: boolean
}>()

const emit = defineEmits<{
  test: []
  refreshModels: []
  selectBatchAccount: [accountId: string]
}>()

const { t } = useI18n({ useScope: 'global' })

type ConnectionTest = ReturnType<typeof useAccountConnectionTest>

const open = defineModel<boolean>({ default: false })
const selectedModel = defineModel<string>('selectedModel', { required: true })
const inputText = defineModel<string>('inputText', { required: true })
const copyText = useCopyText()

function copyResponse(value: string) {
  void copyText(value, {
    successText: t('accounts.connectionTest.responseCopied'),
    emptyErrorText: t('accounts.connectionTest.emptyResponse'),
  })
}

function formatDuration(durationMs: number | null | undefined) {
  return durationMs !== null && durationMs !== undefined
    ? `${(durationMs / 1000).toFixed(2)} s`
    : '-'
}

function connectionLogClass(tone: string) {
  if (tone === 'success')
    return 'text-cp-success-text'
  if (tone === 'danger')
    return 'text-cp-error-text'
  if (tone === 'info')
    return 'text-cp-info-text'
  return 'text-cp-text-secondary'
}
</script>

<template>
  <ZDialog
    v-model="open"
    :title="t('accounts.connectionTest.title')"
    :description="t('accounts.connectionTest.description')"
    type="info"
    width="64rem"
  >
    <div v-if="account" class="flex flex-col gap-4">
      <section
        v-if="batchAccounts.length === 0"
        class="flex items-center justify-between gap-4 rounded-cp-card bg-cp-fill-quaternary px-4 py-3"
      >
        <AccountIdentityCell :account="account" size="lg" show-plan show-notes />
        <AccountStatusBadge
          :status="account.status"
          :error-reason="account.errorReason"
          :error-message="account.errorMessage"
          :rate-limit-recovery-display="account.quota.rateLimitRecoveryDisplay"
          :rate-limit-reason="account.quota.rateLimitReason"
          :protection-rules="account.quota.protectionRules"
          :recovery-probe-required="account.quota.recoveryProbeRequired"
          :next-refresh-at="account.nextRefreshAt"
          :next-refresh-at-display="account.nextRefreshAtDisplay"
          variant="pill"
        />
      </section>

      <section class="rounded-cp-card bg-cp-fill-quaternary px-4 py-3">
        <div class="grid gap-2">
          <div class="flex min-h-8 items-center justify-between gap-3">
            <span class="text-cp-sm font-heavy text-cp-text-quaternary">
              {{ t('accounts.connectionTest.model') }}
            </span>
            <ZIconButton
              size="small"
              :aria-label="t('accounts.connectionTest.refreshModels')"
              :loading="refreshingModels"
              :disabled="status === 'running' || loadingModels"
              @click="emit('refreshModels')"
            >
              <template #loading>
                <RefreshCw class="size-3.5 animate-spin motion-reduce:animate-none" />
              </template>
              <RefreshCw class="size-3.5" />
            </ZIconButton>
          </div>
          <ZSelect
            v-model="selectedModel"
            :aria-label="t('accounts.connectionTest.model')"
            :options="modelOptions"
            :disabled="status === 'running' || loadingModels || refreshingModels"
            :placeholder="loadingModels ? t('accounts.connectionTest.loadingModels') : t('accounts.connectionTest.modelPlaceholder')"
            :empty-text="t('accounts.connectionTest.noModels')"
          />
          <div class="mt-3 grid gap-1.5">
            <span class="text-cp-sm font-heavy text-cp-text-quaternary">
              {{ t('accounts.connectionTest.requestContent') }}
            </span>
            <ZTextarea
              v-model="inputText"
              :aria-label="t('accounts.connectionTest.requestContent')"
              :placeholder="t('accounts.connectionTest.requestContentPlaceholder')"
              :disabled="status === 'running' || batchRunning"
              :rows="3"
              resize="none"
              maxlength="16384"
              spellcheck="false"
              class="font-mono"
            />
          </div>
        </div>
      </section>

      <div :class="batchAccounts.length > 0 ? 'grid gap-4 lg:grid-cols-[minmax(19rem,1fr)_minmax(0,2fr)]' : undefined">
        <section v-if="batchAccounts.length > 0" class="min-w-0 rounded-cp-card bg-cp-fill-quaternary p-3">
          <div class="mb-3 flex items-center justify-between gap-3 px-1">
            <span class="text-cp-sm font-heavy text-cp-text-quaternary">
              {{ t('accounts.connectionTest.batchResults') }}
            </span>
            <span class="text-cp-xs font-emphasis text-cp-text-tertiary">
              {{ t('accounts.connectionTest.batchProgress', { completed: Object.keys(batchResults).length, total: batchAccounts.length }) }}
            </span>
          </div>
          <div class="flex flex-col gap-1.5" role="list" :aria-label="t('accounts.connectionTest.batchResults')">
            <button
              v-for="batchAccount in batchAccounts"
              :key="batchAccount.id"
              type="button"
              class="flex min-w-0 items-center gap-2 rounded-lg border px-3 py-2.5 text-left transition"
              :class="batchAccount.id === batchActiveAccountId
                ? 'border-cp-link bg-cp-bg-container'
                : 'border-transparent bg-cp-bg-container hover:border-cp-border-strong'"
              :aria-current="batchAccount.id === batchActiveAccountId ? 'true' : undefined"
              :disabled="batchRunning"
              @click="emit('selectBatchAccount', batchAccount.id)"
            >
              <AccountIdentityCell :account="batchAccount" class="min-w-0 flex-1" meta-position="secondary" meta-size="xs" />
              <span class="shrink-0 font-mono text-cp-xs font-emphasis text-cp-text-tertiary">
                {{ formatDuration(batchResults[batchAccount.id]?.durationMs) }}
              </span>
              <Check v-if="batchResults[batchAccount.id]?.status === 'success'" class="size-4 shrink-0 text-cp-success-text" />
              <X v-else-if="batchResults[batchAccount.id]?.status === 'error'" class="size-4 shrink-0 text-cp-error-text" />
            </button>
          </div>
        </section>

        <section class="min-w-0 rounded-cp-card bg-cp-fill-quaternary p-4">
          <div class="flex min-w-0 items-start gap-3">
            <span
              class="inline-flex size-10 shrink-0 items-center justify-center rounded-lg"
              :class="statusView.badge"
            >
              <component
                :is="statusView.icon"
                class="size-5"
                :class="[statusView.iconClass, status === 'running' ? 'animate-pulse' : '']"
              />
            </span>
            <div class="min-w-0">
              <p class="m-0 text-[16px] font-heavy text-cp-text">
                {{ statusView.label }}
              </p>
              <p
                class="mt-1.5 mb-0 text-cp leading-normal font-emphasis text-cp-text-secondary"
              >
                {{ statusView.description }}
              </p>
            </div>
          </div>

          <div class="mt-4 grid gap-3 sm:grid-cols-3">
            <div class="rounded-lg bg-cp-bg-container px-3 py-2.5">
              <p class="m-0 text-cp-xs font-heavy text-cp-text-quaternary">
                {{ t('accounts.concurrency.startTime') }}
              </p>
              <p class="mt-1.5 mb-0 font-mono text-cp-sm font-emphasis text-cp-text">
                {{ startedAt || '-' }}
              </p>
            </div>
            <div class="rounded-lg bg-cp-bg-container px-3 py-2.5">
              <p class="m-0 text-cp-xs font-heavy text-cp-text-quaternary">
                {{ t('accounts.connectionTest.completedAt') }}
              </p>
              <p class="mt-1.5 mb-0 font-mono text-cp-sm font-emphasis text-cp-text">
                {{ finishedAt || '-' }}
              </p>
            </div>
            <div class="rounded-lg bg-cp-bg-container px-3 py-2.5">
              <p class="m-0 text-cp-xs font-heavy text-cp-text-quaternary">
                {{ t('accounts.connectionTest.duration') }}
              </p>
              <p class="mt-1.5 mb-0 font-mono text-cp-sm font-emphasis whitespace-nowrap text-cp-text">
                {{ formatDuration(durationMs) }}
              </p>
            </div>
          </div>

          <div class="mt-3 rounded-lg bg-cp-bg-container px-3 py-2.5">
            <p class="m-0 text-cp-xs font-heavy text-cp-text-quaternary">
              {{ t('accounts.connectionTest.model') }}
            </p>
            <p
              class="mt-1.5 mb-0 truncate font-mono text-cp-sm font-emphasis text-cp-text"
              :title="model || '-'"
            >
              {{ model || '-' }}
            </p>
          </div>

          <div class="mt-3 rounded-lg bg-cp-bg-container px-3 py-2.5">
            <p class="m-0 text-cp-xs font-heavy text-cp-text-quaternary">
              {{ t('accounts.connectionTest.events.title') }}
            </p>
            <div class="pt-2">
              <div v-if="logs.length === 0" class="text-cp-sm font-emphasis text-cp-text-quaternary">
                -
              </div>
              <div v-else class="flex flex-col gap-1.5">
                <div
                  v-for="item in logs"
                  :key="item.key"
                  class="grid grid-cols-[54px_minmax(0,1fr)] gap-2 text-cp-sm leading-[1.45] font-emphasis"
                >
                  <span class="font-mono text-cp-text-quaternary">{{ item.time }}</span>
                  <div class="min-w-0">
                    <p
                      class="m-0 wrap-break-word"
                      :class="connectionLogClass(item.tone)"
                    >
                      {{ item.text }}
                    </p>
                    <div v-if="item.detail" class="mt-2 rounded-lg bg-cp-fill-quaternary px-3 py-2">
                      <div class="mb-2 flex items-center justify-between gap-2">
                        <p
                          v-if="item.tone === 'danger'"
                          class="m-0 text-cp-xs font-heavy text-cp-text-quaternary"
                        >
                          {{ t('accounts.connectionTest.diagnostics') }}
                        </p>
                        <span v-else />
                        <ZIconButton
                          v-if="item.key === 'response'"
                          size="small"
                          :aria-label="t('accounts.connectionTest.copyResponse')"
                          @click="copyResponse(content)"
                        >
                          <Copy class="size-3.5" />
                        </ZIconButton>
                      </div>
                      <pre
                        class="m-0 whitespace-pre-wrap wrap-break-word font-mono text-cp-xs leading-[1.6] font-emphasis text-cp-text"
                        v-text="item.detail"
                      />
                    </div>
                  </div>
                </div>
              </div>
            </div>
          </div>
        </section>
      </div>
    </div>

    <template #footer>
      <ZButton @click="open = false">
        {{ t('common.actions.close') }}
      </ZButton>
      <ZButton
        type="primary"
        :loading="status === 'running' || batchRunning"
        :disabled="!account || loadingModels || refreshingModels || !selectedModel || batchRunning"
        @click="emit('test')"
      >
        {{ batchAccounts.length > 0
          ? (Object.keys(batchResults).length > 0 ? t('accounts.connectionTest.batchRetry') : t('accounts.connectionTest.batchTestSelected'))
          : (logs.length > 0 || error ? t('accounts.connectionTest.retry') : t('accounts.connectionTest.start')) }}
      </ZButton>
    </template>
  </ZDialog>
</template>
