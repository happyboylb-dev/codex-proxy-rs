<script setup lang="ts">
import type { Account, AccountDiagnosticRecord, AccountRecentStats } from '@/api'
import { getAccountRecentStats } from '@/api'

import type { HistorySlot } from '@/composables/useCodexDiagnosticStore'

import { useTableColumns, ZCard, ZCheckbox, ZConfirmDialog, ZPageHeader, ZPagination, ZSwitch, ZTable, ZTableColumnSettings } from '@codex-proxy/ui'
import { ChevronDown } from '@lucide/vue'
import { computed, ref, shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import AccountPlanBadge from '@/components/account/AccountPlanBadge.vue'
import AccountGroupMarks from '@/components/AccountGroupMarks.vue'
import LastUsedAtCell from '@/components/LastUsedAtCell.vue'
import ProviderIconGroup from '@/components/ProviderIconGroup.vue'
import { useAccountGroupCatalog } from '@/composables/useAccountGroupCatalog'
import AccountCreateModal from './components/account-create-modal/index.vue'
import AccountImportTasks from './components/account-import-tasks/index.vue'
import AccountQuotaPanel from './components/account-quota-panel/index.vue'
import AccountQuotaSummaryCell from './components/account-quota-summary-cell/index.vue'
import AccountStatusBadge from './components/account-status-badge/index.vue'
import AccountBatchEditModal from './components/AccountBatchEditModal.vue'
import AccountConcurrencyModal from './components/AccountConcurrencyModal.vue'
import AccountConnectionTestModal from './components/AccountConnectionTestModal.vue'
import AccountDiagnosticStatusCell from './components/AccountDiagnosticStatusCell.vue'
import AccountEditModal from './components/AccountEditModal.vue'
import AccountFilters from './components/AccountFilters.vue'
import AccountIdentityCell from './components/AccountIdentityCell.vue'
import AccountOverviewCards from './components/AccountOverviewCards.vue'
import AccountRecentStatsCell from './components/AccountRecentStatsCell.vue'
import AccountResetRemainingCell from './components/AccountResetRemainingCell.vue'
import AccountTableActions from './components/AccountTableActions.vue'
import AccountUsagePanel from './components/AccountUsagePanel.vue'
import BatchCodexDiagnosticModal from './components/BatchCodexDiagnosticModal.vue'
import CodexDiagnosticBanner from './components/CodexDiagnosticBanner.vue'
import CodexDiagnosticModal from './components/CodexDiagnosticModal.vue'
import { useAccountBatchEditor } from './composables/useAccountBatchEditor'
import { useAccountConnectionTest } from './composables/useAccountConnectionTest'
import { useAccountEditor } from './composables/useAccountEditor'
import { useAccountImportTasks } from './composables/useAccountImportTasks'
import { useAccountMutations } from './composables/useAccountMutations'
import { useAccountsQuery } from './composables/useAccountsQuery'
import { useAccountsTable } from './composables/useAccountsTable'
import { accountColumns, currentRecentMinutes } from './constants'

const { t } = useI18n({ useScope: 'global' })

const concurrencyAccount = shallowRef<Account | null>(null)
const showConcurrency = shallowRef(false)
function openConcurrency(account: Account) {
  concurrencyAccount.value = account
  showConcurrency.value = true
}

const selectedIds = ref<Set<string>>(new Set())
const { visibleColumns, columnOptions, setColumnVisible, setColumnOrder, resetColumns } = useTableColumns(accountColumns, 'accounts')
const {
  loading,
  accounts,
  loadAccounts,
  refreshAccountsSilently,
  searchQuery,
  providerQuery,
  statusQuery,
  groupQuery,
  sort,
  accountSummary,
  accountPagination,
  replaceAccount,
  handlePageChange,
  handlePageSizeChange,
  handleSortChange,
} = useAccountsQuery()

const {
  groups,
  loading: groupsLoading,
  loadGroups,
} = useAccountGroupCatalog()

const importTasks = useAccountImportTasks({
  reload: () => Promise.all([
    loadAccounts(),
    loadGroups(),
  ]),
})
const {
  open: showImportTasks,
  tasks: recentImportTasks,
  selectedId: importTaskId,
  detail: importTaskDetail,
  loading: loadingImportTasks,
  stopping: stoppingImportTask,
  error: importTaskError,
  activeCount: activeImportCount,
} = importTasks

const {
  showCreateModal,
  showDeleteModal,
  showSingleDeleteModal,
  pendingDeleteAccount,
  deleteCount,
  recoveringAccountIds,
  refreshingAccountIds,
  refreshingQuotaAccountIds,
  downloadingCatalogAccountIds,
  togglingSchedulingAccountIds,
  deletingAccount,
  creatingAccount,
  authorizingOAuth,
  authorization,
  authorizationCallback,
  batchDeleting,
  exportingAccounts,
  exportDisabledReason,
  reauthorizingAccount,
  createForm,
  handleCreate,
  handleAuthorizeOAuth,
  openCreateAccount,
  clearCreate,
  openReauthorizeAccount,
  requestDeleteAccount,
  handleDelete,
  handleBatchDelete,
  handleExportAccounts,
  handleDownloadModelCatalog,
  handleRecover,
  handleRefresh,
  handleRefreshQuota,
  handleQuotaReset,
  handleToggleScheduling,
} = useAccountMutations({
  onImportTaskCreated: importTasks.created,
  accounts,
  selectedIds,
  reload: () => Promise.all([
    loadAccounts(),
    loadGroups(),
  ]),
  replaceAccount,
})

const {
  showConnectionTestModal,
  testingAccount,
  connectionTestStatus,
  connectionTestModel,
  connectionTestContent,
  connectionTestInputText,
  connectionTestLogs,
  connectionTestError,
  connectionTestStartedAt,
  connectionTestFinishedAt,
  connectionTestDurationMs,
  testingConnectionIds,
  loadingConnectionTestModels,
  refreshingConnectionTestModels,
  connectionTestSelectedModel,
  connectionTestModelOptions,
  connectionTestStatusView,
  connectionTestBatchAccounts,
  connectionTestBatchActiveAccountId,
  connectionTestBatchResults,
  connectionTestBatchRunning,
  openConnectionTest,
  openBatchConnectionTest,
  selectBatchAccount,
  handleRefreshConnectionTestModels,
  handleTestConnection,
} = useAccountConnectionTest({ reload: refreshAccountsSilently })

const selectedAccounts = computed(() => accounts.value.filter(account => selectedIds.value.has(account.id)))

const {
  expandedAccountIds,
  allSelected,
  indeterminate,
  selectedRowKeys,
  expandedRowKeys,
  toggleSelection,
  toggleExpanded,
  toggleAll,
} = useAccountsTable(accounts, selectedIds)

const {
  showBatchEditModal,
  schedulingEnabled: batchSchedulingEnabled,
  concurrencyLimit: batchConcurrencyLimit,
  weight: batchWeight,
  modelAccess: batchModelAccess,
  editedFields: batchEditedFields,
  catalogAccountId: batchCatalogAccountId,
  editingCount: batchEditingCount,
  proxyMode: batchProxyMode,
  proxyId: batchProxyId,
  selectedGroupIds: batchGroupIds,
  saving: savingBatchEdit,
  open: openBatchEdit,
  save: saveBatchEdit,
} = useAccountBatchEditor({
  accounts,
  selectedIds,
  reloadAccounts: loadAccounts,
  reloadGroups: loadGroups,
})

const {
  apiKey: editingApiKey,
  oauthTransport: editingOAuthTransport,
  configurationReady,
  showEditModal,
  editingAccount,
  name: editingName,
  notes: editingNotes,
  schedulingEnabled,
  concurrencyLimit: editingConcurrencyLimit,
  weight: editingWeight,
  modelAccess: editingModelAccess,
  proxyMode: editingProxyMode,
  proxyId: editingProxyId,
  selectedGroupIds: editingGroupIds,
  saving: savingAccountEdit,
  open: openAccountEdit,
  save: saveAccountEdit,
  clearCredentials,
} = useAccountEditor({
  reloadAccounts: loadAccounts,
  reloadGroups: loadGroups,
})

// 单账号诊断弹窗状态
const showSingleDiagnosticModal = ref(false)
const singleDiagnosticAccount = shallowRef<Account | null>(null)
const singleDiagnosticRecord = shallowRef<AccountDiagnosticRecord | null>(null)

function handleOpenSingleDiagnostic(account: Account, slot?: HistorySlot) {
  singleDiagnosticAccount.value = account
  singleDiagnosticRecord.value = slot?.record ?? null
  showSingleDiagnosticModal.value = true
}

// 批量诊断弹窗状态
const showBatchDiagnosticModal = ref(false)
const batchDiagnosticInitialTab = ref<'setup' | 'results' | 'switch_logs'>('setup')
const batchDiagnosticTargetIds = ref<string[]>([])

function openBatchDiagnosticModal(tab: 'setup' | 'results' | 'switch_logs' = 'setup', targetIds?: string[]) {
  batchDiagnosticInitialTab.value = tab
  batchDiagnosticTargetIds.value = targetIds ?? []
  showBatchDiagnosticModal.value = true
}

const recentMinutes = ref(3)
const recentStatsMap = ref<Record<string, AccountRecentStats>>({})
const loadingRecentStats = ref(false)

async function loadRecentStats() {
  try {
    loadingRecentStats.value = true
    const res = await getAccountRecentStats({ minutes: recentMinutes.value })
    recentStatsMap.value = res.stats ?? {}
  } catch {
    // 失败静默处理
  } finally {
    loadingRecentStats.value = false
  }
}

watch(recentMinutes, (val) => {
  if (val && val >= 1) {
    currentRecentMinutes.value = val
    void loadRecentStats()
  }
}, { immediate: true })

async function handleManualRefresh() {
  await Promise.all([
    loadAccounts(),
    loadGroups(),
    loadRecentStats(),
  ])
}

function formatDateTime(value: string | null | undefined): string {
  if (!value)
    return ''
  const [date, ...rest] = value.trim().split(/\s+/)
  return rest.length > 0 ? `${date}\n${rest.join(' ')}` : date ?? ''
}
</script>

<template>
  <div class="flex min-h-0 w-full flex-col xl:h-full xl:overflow-hidden">
    <ZPageHeader
      :title="t('navigation.accounts')"
      :description="t('accounts.page.description')"
    />

    <AccountOverviewCards :summary="accountSummary" :accounts="accounts" />

    <CodexDiagnosticBanner
      class="mt-4"
      @open-schedule="openBatchDiagnosticModal('setup')"
      @open-results="openBatchDiagnosticModal('results')"
      @open-switch-logs="openBatchDiagnosticModal('switch_logs')"
      @run-all="openBatchDiagnosticModal('setup', accounts.map(a => a.id))"
    />

    <ZCard
      class="mt-2 flex flex-col xl:h-[calc(100dvh-320px)] xl:min-h-125"
    >
      <template #header>
        <AccountFilters
          v-model:search="searchQuery"
          v-model:status="statusQuery"
          v-model:provider="providerQuery"
          v-model:group="groupQuery"
          v-model:recent-minutes="recentMinutes"
          :groups="groups"
          :groups-loading="groupsLoading"
          :loading="loading"
          @refresh="handleManualRefresh"
          :selected-count="selectedIds.size"
          :batch-deleting="batchDeleting"
          :batch-testing="connectionTestBatchRunning"
          :exporting-accounts="exportingAccounts"
          :export-disabled-reason="exportDisabledReason"
          :has-import-tasks="recentImportTasks.length > 0"
          :active-import-count="activeImportCount"
          @import-tasks="showImportTasks = true"
          @delete-selected="showDeleteModal = true"
          @export-selected="handleExportAccounts"
          @create="openCreateAccount"
          @edit-selected="openBatchEdit"
          @test-selected="openBatchConnectionTest(selectedAccounts)"
          @diagnostic-selected="openBatchDiagnosticModal('setup', Array.from(selectedIds))"
        >
          <template #actions>
            <ZTableColumnSettings
              :options="columnOptions"
              @change="setColumnVisible"
              @reorder="setColumnOrder"
              @reset="resetColumns"
            />
          </template>
        </AccountFilters>
      </template>

      <template #body>
        <div class="flex min-h-0 flex-col xl:h-full">
          <ZTable
            class="h-100! min-h-100 flex-none [--cp-table-row-height:72px] xl:h-auto! xl:min-h-0 xl:flex-1"
            :columns="visibleColumns"
            :data="accounts"
            :loading="loading"
            :selected-row-keys="selectedRowKeys"
            :expanded-row-keys="expandedRowKeys"
            :sort="sort"
            :empty-text="t('accounts.page.noAccountDataYet')"
            @sort-change="handleSortChange"
          >
            <template #expander="{ row }">
              <button
                type="button"
                class="inline-flex size-6 cursor-pointer items-center justify-center rounded-md border-0 bg-transparent text-cp-text-secondary transition hover:bg-cp-bg-text-hover hover:text-cp-text"
                :title="expandedAccountIds.has(row.id) ? t('accounts.page.collapseStatistics') : t('accounts.page.expandStatistics')"
                @click.stop="toggleExpanded(row.id)"
              >
                <ChevronDown
                  class="size-3.5 transition-transform"
                  :class="expandedAccountIds.has(row.id) ? '' : '-rotate-90'"
                />
              </button>
            </template>

            <template #header-selection>
              <ZCheckbox
                :model-value="allSelected"
                :indeterminate="indeterminate"
                :aria-label="t('accounts.page.selectAccountOnCurrentPage')"
                @update:model-value="toggleAll"
              />
            </template>

            <template #selection="{ row }">
              <ZCheckbox
                :model-value="selectedIds.has(row.id)"
                :aria-label="t('accounts.page.selectAccount')"
                @update:model-value="toggleSelection(row.id)"
              />
            </template>

            <template #identity="{ row }">
              <AccountIdentityCell :account="row" show-notes />
            </template>

            <template #name="{ row }">
              <span class="block max-w-full truncate text-center" :title="row.name">
                {{ row.name }}
              </span>
            </template>

            <template #provider="{ row }">
              <ProviderIconGroup
                :provider="row.provider"
                :authentication-kind="row.authenticationKind"
              />
            </template>

            <template #outboundProxyName="{ row }">
              <span
                class="block max-w-full truncate text-center"
                :title="row.outboundProxyName || row.outboundProxyEndpoint || undefined"
              >
                {{ row.outboundProxyName || row.outboundProxyEndpoint || '' }}
              </span>
            </template>

            <template #status="{ row }">
              <div class="flex items-center justify-center gap-2">
                <ZSwitch
                  :model-value="row.enabled"
                  :disabled="togglingSchedulingAccountIds.has(row.id)"
                  :aria-label="row.enabled ? t('accounts.actions.disableScheduling') : t('accounts.actions.enableScheduling')"
                  @update:model-value="handleToggleScheduling(row)"
                />
                <AccountStatusBadge
                  :status="row.status"
                  :error-reason="row.errorReason"
                  :error-message="row.errorMessage"
                  :rate-limit-recovery-display="row.quota.rateLimitRecoveryDisplay"
                  :rate-limit-reason="row.quota.rateLimitReason"
                  :protection-rules="row.quota.protectionRules"
                  :recovery-probe-required="row.quota.recoveryProbeRequired"
                  :next-refresh-at="row.nextRefreshAt"
                  :next-refresh-at-display="row.nextRefreshAtDisplay"
                />
              </div>
            </template>

            <template #diagnostic="{ row }">
              <AccountDiagnosticStatusCell
                :account="row"
                @open-diagnostic="handleOpenSingleDiagnostic"
              />
            </template>

            <template #planType="{ row }">
              <div class="flex min-w-0 justify-center">
                <AccountPlanBadge :authentication-kind="row.authenticationKind" :plan-type="row.planType" :plan-type-display="row.planTypeDisplay" />
              </div>
            </template>

            <template #accountBenefits="{ row }">
              <div class="min-w-0 whitespace-pre-line text-center text-cp-sm leading-tight text-cp-text-secondary">
                <div>
                  {{ row.resetCredits ? t('accounts.fields.resetCards', { count: row.resetCredits.availableCount, expiresAt: row.resetCredits.expiresAtDisplay || t('common.values.unknown') }) : t('accounts.fields.resetCardsUnavailable') }}
                </div>
                <div>
                  {{ row.subscription ? t('accounts.fields.subscriptionEndsIn', { expiresAt: row.subscription.expiresAtDisplay, days: row.subscription.daysRemaining }) : t('accounts.fields.subscriptionUnavailable') }}
                </div>
                <div>
                  {{ t('accounts.fields.retainedCostSummary', { amount: row.retainedCostUsdDisplay || '—' }) }}
                </div>
              </div>
            </template>

            <template #usage="{ row }">
              <AccountQuotaSummaryCell :account="row" @show-concurrency="openConcurrency(row)" />
            </template>

            <template #resetRemaining="{ row }">
              <AccountResetRemainingCell :account="row" />
            </template>

            <template #recentStats="{ row }">
              <AccountRecentStatsCell :stats="recentStatsMap[row.id]" />
            </template>

            <template #groups="{ row }">
              <div class="flex w-full justify-center">
                <AccountGroupMarks :groups="row.groups" />
              </div>
            </template>

            <template #lastUsedAt="{ row }">
              <LastUsedAtCell :value="row.usage.lastUsedAt" :full-display="row.usage.lastUsedAtFullDisplay" />
            </template>

            <template #addedAtDisplay="{ row }">
              <div
                v-if="row.addedAtDisplay"
                class="whitespace-pre-line! font-mono text-cp-sm tabular-nums text-cp-text-secondary leading-tight"
                :title="row.addedAtDisplay"
              >
                {{ formatDateTime(row.addedAtDisplay) }}
              </div>
            </template>

            <template #accessTokenExpiresAtDisplay="{ row }">
              <div
                v-if="row.accessTokenExpiresAtDisplay"
                class="whitespace-pre-line! font-mono text-cp-sm tabular-nums text-cp-text-secondary leading-tight"
                :title="row.accessTokenExpiresAtDisplay"
              >
                {{ formatDateTime(row.accessTokenExpiresAtDisplay) }}
              </div>
            </template>

            <template #actions="{ row }">
              <AccountTableActions
                :account="row"
                :deleting="deletingAccount"
                :downloading-catalog="downloadingCatalogAccountIds.has(row.id)"
                :recovering="recoveringAccountIds.has(row.id)"
                :refreshing="refreshingAccountIds.has(row.id)"
                :testing="testingConnectionIds.has(row.id)"
                :toggling-scheduling="togglingSchedulingAccountIds.has(row.id)"
                @edit="openAccountEdit"
                @delete="requestDeleteAccount"
                @download-model-catalog="handleDownloadModelCatalog"
                @recover="handleRecover"
                @refresh="handleRefresh"
                @reauthorize="openReauthorizeAccount"
                @test="openConnectionTest"
                @diagnostic="handleOpenSingleDiagnostic"
                @toggle-scheduling="handleToggleScheduling"
              />
            </template>

            <template #expanded="{ row }">
              <div class="grid items-stretch gap-3 p-4 lg:grid-cols-[1.05fr_2.45fr] xl:min-h-77">
                <AccountQuotaPanel
                  :account="row"
                  :refreshing="refreshingQuotaAccountIds.has(row.id)"
                  @account-updated="void replaceAccount($event)"
                  @quota-reset="handleQuotaReset"
                  @refresh-quota="handleRefreshQuota"
                />
                <AccountUsagePanel :account="row" />
              </div>
            </template>
          </ZTable>
          <ZPagination
            v-bind="accountPagination"
            :disabled="loading"
            @current-change="handlePageChange"
            @size-change="handlePageSizeChange"
          />
        </div>
      </template>
    </ZCard>

    <AccountConcurrencyModal v-model="showConcurrency" :account="concurrencyAccount" />

    <AccountConnectionTestModal
      v-model="showConnectionTestModal"
      v-model:selected-model="connectionTestSelectedModel"
      v-model:input-text="connectionTestInputText"
      :account="testingAccount"
      :content="connectionTestContent"
      :duration-ms="connectionTestDurationMs"
      :error="connectionTestError"
      :finished-at="connectionTestFinishedAt"
      :loading-models="loadingConnectionTestModels"
      :refreshing-models="refreshingConnectionTestModels"
      :logs="connectionTestLogs"
      :model="connectionTestModel"
      :batch-accounts="connectionTestBatchAccounts"
      :batch-active-account-id="connectionTestBatchActiveAccountId"
      :batch-results="connectionTestBatchResults"
      :batch-running="connectionTestBatchRunning"
      :model-options="connectionTestModelOptions"
      :started-at="connectionTestStartedAt"
      :status="connectionTestStatus"
      :status-view="connectionTestStatusView"
      @refresh-models="handleRefreshConnectionTestModels()"
      @test="handleTestConnection()"
      @select-batch-account="selectBatchAccount"
    />

    <AccountImportTasks
      v-model="showImportTasks"
      :tasks="recentImportTasks"
      :selected-id="importTaskId"
      :detail="importTaskDetail"
      :loading="loadingImportTasks"
      :stopping="stoppingImportTask"
      :error="importTaskError"
      @select="importTasks.select"
      @refresh="importTasks.refresh"
      @stop="importTasks.stop"
      @after-leave="importTasks.refresh(true)"
      @view-accounts="showImportTasks = false; loadAccounts()"
    />

    <AccountCreateModal
      v-model="showCreateModal"
      v-model:form="createForm"
      v-model:callback="authorizationCallback"
      :authorization="authorization"
      :account="reauthorizingAccount"
      :groups="groups"
      :groups-loading="groupsLoading"
      :oauth-loading="authorizingOAuth"
      :reauthorizing="Boolean(reauthorizingAccount)"
      :saving="creatingAccount"
      @create="handleCreate"
      @generate-oauth="handleAuthorizeOAuth"
      @after-leave="clearCreate"
    />

    <AccountEditModal
      v-model="showEditModal"
      v-model:api-key="editingApiKey"
      v-model:oauth-transport="editingOAuthTransport"
      v-model:name="editingName"
      v-model:notes="editingNotes"
      v-model:enabled="schedulingEnabled"
      v-model:concurrency-limit="editingConcurrencyLimit"
      v-model:weight="editingWeight"
      v-model:model-access="editingModelAccess"
      v-model:proxy-mode="editingProxyMode"
      v-model:proxy-id="editingProxyId"
      v-model:selected-group-ids="editingGroupIds"
      :configuration-ready="configurationReady"
      :account="editingAccount"
      :groups="groups"
      :groups-loading="groupsLoading"
      :saving="savingAccountEdit"
      @save="saveAccountEdit"
      @after-leave="clearCredentials"
    />

    <AccountBatchEditModal
      v-model="showBatchEditModal"
      v-model:enabled="batchSchedulingEnabled"
      v-model:concurrency-limit="batchConcurrencyLimit"
      v-model:weight="batchWeight"
      v-model:model-access="batchModelAccess"
      v-model:proxy-mode="batchProxyMode"
      v-model:proxy-id="batchProxyId"
      v-model:selected-group-ids="batchGroupIds"
      :catalog-account-id="batchCatalogAccountId"
      :selected-count="batchEditingCount"
      :edited-fields="batchEditedFields"
      :groups="groups"
      :groups-loading="groupsLoading"
      :saving="savingBatchEdit"
      @save="saveBatchEdit"
    />

    <!-- 单账号诊断弹窗 -->
    <CodexDiagnosticModal
      v-model="showSingleDiagnosticModal"
      :account="singleDiagnosticAccount"
      :initial-record="singleDiagnosticRecord"
    />

    <!-- 批量诊断弹窗 -->
    <BatchCodexDiagnosticModal
      v-model="showBatchDiagnosticModal"
      :accounts="accounts"
      :selected-account-ids="batchDiagnosticTargetIds"
      :groups="groups"
      :initial-tab="batchDiagnosticInitialTab"
    />

    <ZConfirmDialog
      v-model="showDeleteModal"
      :title="t('common.actions.delete')"
      :description="t('accounts.page.deleteDescription')"
      destructive
      :confirm-text="t('common.actions.delete')"
      :loading="batchDeleting"
      @confirm="handleBatchDelete"
    >
      <p class="m-0">
        {{ t('accounts.page.batchDeleteDescription', { count: deleteCount }) }}
      </p>
    </ZConfirmDialog>

    <ZConfirmDialog
      v-model="showSingleDeleteModal"
      :title="t('accounts.actions.deleteAccount')"
      :description="t('accounts.page.deleteDescription')"
      destructive
      :confirm-text="t('common.actions.delete')"
      :loading="deletingAccount"
      @confirm="handleDelete"
    >
      <p class="m-0">
        {{ t('accounts.page.delete', { value: pendingDeleteAccount?.email
          || pendingDeleteAccount?.accountId
          || pendingDeleteAccount?.id
          || t('accounts.page.thisAccount') }) }}
      </p>
    </ZConfirmDialog>
  </div>
</template>
