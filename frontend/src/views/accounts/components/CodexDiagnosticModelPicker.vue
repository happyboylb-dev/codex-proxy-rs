<script setup lang="ts">
import { ZInput } from '@codex-proxy/ui'
import { Check, Search } from '@lucide/vue'
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'

const props = defineProps<{
  models: string[]
  modelValue: string[]
  disabled?: boolean
}>()

const emit = defineEmits<{
  'update:modelValue': [models: string[]]
}>()

const { t } = useI18n({ useScope: 'global' })
const query = ref('')

const matches = computed(() =>
  props.models.filter(model =>
    model.toLowerCase().includes(query.value.trim().toLowerCase()),
  ),
)

function toggle(model: string) {
  if (props.disabled)
    return
  if (props.modelValue.includes(model)) {
    emit('update:modelValue', props.modelValue.filter(selected => selected !== model))
  }
  else {
    emit('update:modelValue', [...props.modelValue, model])
  }
}
</script>

<template>
  <div class="flex flex-col gap-2">
    <ZInput
      v-model="query"
      type="search"
      :placeholder="t('accounts.diagnostic.singleModal.search')"
      :disabled="disabled"
    >
      <template #prefix>
        <Search class="size-4 text-z-text-tertiary" />
      </template>
    </ZInput>

    <div class="flex items-center justify-between text-xs text-z-text-secondary py-1">
      <span>
        {{ query.trim()
          ? t('accounts.diagnostic.singleModal.matchedCount', { count: matches.length })
          : t('accounts.diagnostic.singleModal.modelCount', { count: matches.length }) }}
      </span>
      <button
        type="button"
        class="text-xs text-z-link hover:underline disabled:opacity-40"
        :disabled="disabled || modelValue.length === 0"
        @click="emit('update:modelValue', [])"
      >
        {{ t('accounts.diagnostic.singleModal.clear') }}
      </button>
    </div>

    <div class="max-h-60 overflow-y-auto rounded-lg border border-z-border bg-z-bg-container divide-y divide-z-border-secondary">
      <button
        v-for="model in matches"
        :key="model"
        type="button"
        class="flex w-full items-center justify-between px-3 py-2 text-left text-xs transition hover:bg-z-bg-text-hover focus:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-z-control-outline"
        :class="modelValue.includes(model) ? 'bg-z-primary-container/60 text-z-primary-on-container' : 'text-z-text'"
        :disabled="disabled"
        @click="toggle(model)"
      >
        <div class="flex items-center gap-2 min-w-0">
          <span
            class="flex size-4 shrink-0 items-center justify-center rounded border transition"
            :class="modelValue.includes(model) ? 'border-z-primary bg-z-primary text-z-text-light-solid' : 'border-z-border bg-z-bg-container'"
          >
            <Check v-if="modelValue.includes(model)" class="size-3" />
          </span>
          <span class="font-mono truncate">{{ model }}</span>
        </div>

        <span
          v-if="modelValue.includes(model)"
          class="shrink-0 text-[11px] font-semibold text-z-primary-text"
        >
          #{{ modelValue.indexOf(model) + 1 }}
        </span>
      </button>

      <div v-if="matches.length === 0" class="py-6 text-center text-xs text-z-text-tertiary">
        {{ t('accounts.diagnostic.singleModal.noModels') }}
      </div>
    </div>
  </div>
</template>
