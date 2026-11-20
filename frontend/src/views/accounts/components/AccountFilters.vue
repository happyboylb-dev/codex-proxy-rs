<script setup lang="ts">
import type { AccountGroupRef } from '@/api'

import { ZButton, ZIconButton, ZInput, ZInputNumber, ZMenuItem, ZPopover, ZSelect } from '@codex-proxy/ui'
import { Download, ListTodo, MoreHorizontal, Pencil, RotateCcw, Search, Sparkles, Trash2, Upload, Wifi } from '@lucide/vue'

import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import ProviderFilter from '@/components/ProviderFilter.vue'
import { accountStatusFilterOptions } from '../constants'

const props = defineProps<{
  loading?: boolean
  hasImportTasks: boolean
  activeImportCount: number
  selectedCount: number
  batchDeleting: boolean
  batchTesting: boolean
  exportingAccounts: boolean
  exportDisabledReason: string
  groups: AccountGroupRef[]
  groupsLoading: boolean
}>()

const emit = defineEmits<{
  refresh: []
  deleteSelected: []
  exportSelected: []
  importTasks: []
  create: []
  editSelected: []
  testSelected: []
  diagnosticSelected: []
}>()

const { t } = useI18n({ useScope: 'global' })

const search = defineModel<string>('search', { required: true })
const status = defineModel<string>('status', { required: true })
const provider = defineModel<string>('provider', { required: true })
const group = defineModel<string>('group', { required: true })
const recentMinutes = defineModel<number>('recentMinutes', { default: 3 })
const groupOptions = computed(() => [
  {
    label: t('accounts.filters.allGroups'),
    value: 'all',
  },
  {
    label: t('accounts.filters.ungroupedAccounts'),
    value: 'ungrouped',
  },
  ...props.groups.map(group => ({
    label: group.name,
    value: group.id,
  })),
])
</script>

<template>
  <div class="flex flex-col gap-3">
    <div
      class="grid grid-cols-2 gap-2 sm:grid-cols-4 xl:flex xl:flex-wrap xl:items-center"
    >
      <ZInput
        v-model="search"
        :aria-label="t('accounts.filters.searchLabel')"
        :placeholder="t('accounts.filters.searchLabel')"
        clearable
        class="col-span-2 w-full sm:col-span-1 xl:w-56 xl:shrink-0"
      >
        <template #prefix>
          <Search class="size-4.5 text-z-text-tertiary" />
        </template>
      </ZInput>

      <ZSelect
        v-model="status"
        :options="accountStatusFilterOptions"
        class="col-span-1 w-full xl:w-36 xl:shrink-0"
      />

      <ZSelect
        v-model="group"
        :options="groupOptions"
        :loading="groupsLoading"
        class="col-span-1 w-full xl:w-36 xl:shrink-0"
      />

      <ProviderFilter
        v-model="provider"
        class="col-span-2 w-full sm:col-span-1 xl:w-auto xl:shrink-0"
      />

      <div class="flex items-center gap-1.5 text-z-xs text-z-text-secondary shrink-0">
        <span class="whitespace-nowrap">{{ t('accounts.recentStats.filterLabel') }}</span>
        <ZInputNumber
          v-model="recentMinutes"
          :min="1"
          :max="1440"
          :aria-label="t('accounts.recentStats.filterLabel')"
          class="w-20! font-mono"
        />
        <span class="whitespace-nowrap">{{ t('accounts.recentStats.minuteUnit') }}</span>
      </div>

      <ZIconButton
        size="default"
        :aria-label="t('accounts.filters.refreshAccounts')"
        :title="t('accounts.filters.refreshAccounts')"
        :loading="loading"
        :disabled="loading"
        class="shrink-0"
        @click="emit('refresh')"
      >
        <template #loading>
          <RotateCcw class="size-4.5 animate-spin motion-reduce:animate-none" />
        </template>
        <RotateCcw class="size-4.5" />
      </ZIconButton>
    </div>

    <div
      class="flex w-full min-w-0 flex-wrap items-center justify-end gap-2 xl:ml-auto xl:w-auto xl:shrink-0 xl:self-end"
    >
      <ZPopover v-if="selectedCount > 0" placement="bottom-end">
        <template #reference="{ open }">
          <ZIconButton
            variant="plain"
            :aria-label="t('accounts.actions.moreActions')"
            :pressed="open"
            :aria-expanded="open"
          >
            <MoreHorizontal class="size-4.5" aria-hidden="true" />
          </ZIconButton>
        </template>

        <template #default="{ close }">
          <div class="w-36 p-1.5">
            <ZMenuItem @click="(close(), emit('editSelected'))">
              <template #icon>
                <Pencil class="size-3.5 text-z-text-quaternary" />
              </template>
              {{ t('accounts.filters.editSelected', { count: selectedCount }) }}
            </ZMenuItem>
            <ZMenuItem @click="(close(), emit('diagnosticSelected'))">
              <template #icon>
                <Sparkles class="size-3.5 text-purple-600 dark:text-purple-400" />
              </template>
              {{ t('accounts.diagnostic.diagnosticSelected', { count: selectedCount }) }}
            </ZMenuItem>
            <ZMenuItem
              :loading="batchTesting"
              :disabled="batchTesting"
              @click="(close(), emit('testSelected'))"
            >
              <template #icon>
                <Wifi class="size-3.5 text-z-text-quaternary" />
              </template>
              {{ t('accounts.filters.testSelected', { count: selectedCount }) }}
            </ZMenuItem>
            <ZMenuItem
              :loading="exportingAccounts"
              :disabled="Boolean(exportDisabledReason)"
              :title="exportDisabledReason || undefined"
              :aria-description="exportDisabledReason || undefined"
              @click="(close(), emit('exportSelected'))"
            >
              <template #icon>
                <Download class="size-3.5 text-z-text-quaternary" />
              </template>
              {{ t('accounts.filters.exportSelected', { count: selectedCount }) }}
            </ZMenuItem>
            <ZMenuItem
              type="danger"
              :loading="batchDeleting"
              @click="(close(), emit('deleteSelected'))"
            >
              <template #icon>
                <Trash2 class="size-3.5" />
              </template>
              {{ t('accounts.filters.deleteSelected', { count: selectedCount }) }}
            </ZMenuItem>
          </div>
        </template>
      </ZPopover>
      <ZButton v-if="hasImportTasks" class="whitespace-nowrap" @click="emit('importTasks')">
        <ListTodo class="size-4" />
        {{ t('accounts.filters.importTasks') }} <span v-if="activeImportCount" class="font-mono text-z-link">{{ activeImportCount }}</span>
      </ZButton>
      <slot name="actions" />
      <ZButton type="primary" class="whitespace-nowrap" @click="emit('create')">
        <Upload class="size-4" />
        {{ t('accounts.filters.importAccount') }}
      </ZButton>
    </div>
  </div>
</template>
