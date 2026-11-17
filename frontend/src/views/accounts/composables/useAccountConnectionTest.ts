import type { Account, AccountModelsResponse } from '@/api'
import { CheckCircle2, Clock3, Wifi, XCircle } from '@lucide/vue'
import { useEventSource } from '@vueuse/core'

import { clamp } from 'es-toolkit'
import { computed, onBeforeUnmount, ref, shallowRef, watch } from 'vue'
import { getAccountModels, refreshAccountModels } from '@/api'
import { API_BASE_URL } from '@/api/constants'
import { useIdSet } from '@/composables/useIdSet'
import { useRequestState } from '@/composables/useRequestState'
import { t } from '@/i18n'
import { notification as ZNotification } from '@/utils/notification'
import { errorMessage, withMinimumDuration } from '@/utils/operation'

interface ConnectionTestRun {
  accountId: string
  resolve: () => void
}

interface BatchConnectionTestState {
  account: Account
  model: string
  status: ConnectionTestStatus
  content: string
  logs: ConnectionTestLog[]
  error: string
  startedAt: string
  finishedAt: string
  durationMs: number | null
  startedAtMs: number
  source?: EventSource
}

export type ConnectionTestStatus = 'idle' | 'running' | 'success' | 'error'
type ConnectionTestLogTone = 'normal' | 'info' | 'success' | 'danger'

interface ConnectionTestModelOption {
  label: string
  value: string
}

export interface ConnectionTestLog {
  key: string
  time: string
  text: string
  tone: ConnectionTestLogTone
  detail: string
  failureMessage?: string
}

export interface ConnectionTestResultSnapshot {
  status: ConnectionTestStatus
  model: string
  content: string
  logs: ConnectionTestLog[]
  error: string
  startedAt: string
  finishedAt: string
  durationMs: number | null
}

interface ConnectionTestRequestPayload {
  input?: Array<{ content?: Array<{ type?: string, text?: string }> }>
}

interface ConnectionTestStartEvent {
  type: 'test_start'
  text?: string
  model?: string
}

interface ConnectionTestRequestEvent {
  type: 'request'
  payload?: ConnectionTestRequestPayload
}

interface ConnectionTestStatusEvent {
  type: 'status'
  text?: string
}

interface ConnectionTestContentEvent {
  type: 'content'
  text?: string
}

interface ConnectionTestCompleteEvent {
  type: 'test_complete'
  success: boolean
  error?: string
}

type ConnectionTestFailureSource = 'gateway' | 'provider' | 'upstream'
type ConnectionTestSendState = 'not_sent' | 'sent' | 'ambiguous'

interface ConnectionTestFailureEvent {
  type: 'error'
  source?: ConnectionTestFailureSource
  gatewayErrorCode?: string
  proxyHint?: string | null
  sendState?: ConnectionTestSendState | null
  error?: string
  providerErrorCode?: string | null
  providerErrorType?: string | null
  upstreamStatus?: number | null
  upstreamContentType?: string | null
  upstreamBody?: string | null
}

interface ConnectionTestTimestamp { occurredAtDisplay: string, timeDisplay: string }

type ConnectionTestEvent = ConnectionTestTimestamp & (
  | ConnectionTestStartEvent
  | ConnectionTestRequestEvent
  | ConnectionTestStatusEvent
  | ConnectionTestContentEvent
  | ConnectionTestCompleteEvent
  | ConnectionTestFailureEvent
)

const CONNECTION_TEST_EVENT_TYPES = new Set<ConnectionTestEvent['type']>([
  'test_start',
  'request',
  'status',
  'content',
  'test_complete',
  'error',
])

const CONNECTION_TEST_FAILURE_TEXT = computed<Record<string, string>>(() => ({
  invalid_request: t('accounts.connectionTest.errors.invalidRequest'),
  unsupported: t('accounts.connectionTest.errors.unsupported'),
  unauthorized: t('accounts.connectionTest.errors.credentials'),
  policy_denied: t('accounts.connectionTest.errors.policyRejected'),
  model_not_found: t('accounts.connectionTest.errors.modelNotFound'),
  no_available_provider: t('accounts.connectionTest.errors.accountUnavailable'),
  account_capacity_unavailable: t('accounts.connectionTest.errors.capacityUnavailable'),
  provider_infrastructure_unavailable: t('accounts.connectionTest.errors.infrastructureUnavailable'),
  rate_limited: t('accounts.connectionTest.errors.rateLimited'),
  upstream_unavailable: t('accounts.connectionTest.errors.upstreamUnavailable'),
  timeout: t('accounts.connectionTest.errors.timeout'),
  cancelled: t('accounts.connectionTest.errors.canceled'),
  internal_error: t('accounts.connectionTest.errors.internal'),
}))

const CONNECTION_TEST_SOURCE_LABEL = computed<Record<ConnectionTestFailureSource, string>>(() => ({
  gateway: t('accounts.connectionTest.stages.gateway'),
  provider: t('accounts.connectionTest.stages.provider'),
  upstream: t('accounts.connectionTest.stages.upstream'),
}))

function parseConnectionTestEvent(raw: string): ConnectionTestEvent | null {
  const value: unknown = JSON.parse(raw)
  if (!value || typeof value !== 'object' || !('type' in value) || typeof value.type !== 'string')
    throw new TypeError('invalid connection-test event')
  if (!CONNECTION_TEST_EVENT_TYPES.has(value.type as ConnectionTestEvent['type']))
    return null
  return value as ConnectionTestEvent
}

function connectionTestFailureText(event: ConnectionTestFailureEvent) {
  if (event.source === 'provider' && event.sendState === 'not_sent') {
    switch (event.proxyHint) {
      case 'invalid_configuration': return t('accounts.connectionTest.errors.proxyInvalid')
      case 'unreachable': return t('accounts.connectionTest.errors.proxyUnreachable')
      case 'tunnel_failed': return t('accounts.connectionTest.errors.proxyTunnelFailed')
      case 'check_proxy': return t('accounts.connectionTest.errors.checkProxy')
    }
    if (event.gatewayErrorCode === 'upstream_unavailable')
      return t('accounts.connectionTest.errors.notSent')
  }
  return event.gatewayErrorCode
    ? CONNECTION_TEST_FAILURE_TEXT.value[event.gatewayErrorCode] || t('accounts.connectionTest.errors.unknown')
    : t('accounts.connectionTest.errors.failed')
}

function connectionTestFailureLabel(event: ConnectionTestFailureEvent) {
  return event.source
    ? CONNECTION_TEST_SOURCE_LABEL.value[event.source] || t('accounts.connectionTest.failed')
    : t('accounts.connectionTest.failed')
}

function connectionTestFailureDiagnostics(event: ConnectionTestFailureEvent) {
  return {
    error: event.error ?? null,
    gatewayErrorCode: event.gatewayErrorCode ?? null,
    proxyHint: event.proxyHint ?? null,
    sendState: event.sendState ?? null,
    upstreamStatus: event.upstreamStatus ?? null,
    providerErrorCode: event.providerErrorCode ?? null,
    providerErrorType: event.providerErrorType ?? null,
    upstreamContentType: event.upstreamContentType ?? null,
    upstreamBody: event.upstreamBody ?? null,
  }
}

export function useAccountConnectionTest(options: { reload: () => Promise<unknown> }) {
  const showConnectionTestModal = shallowRef(false)
  const testingAccount = shallowRef<Account | null>(null)
  const connectionTestStatus = shallowRef<ConnectionTestStatus>('idle')
  const connectionTestModel = shallowRef('')
  const connectionTestContent = shallowRef('')
  const connectionTestInputText = shallowRef('hi')
  const connectionTestLogs = ref<ConnectionTestLog[]>([])
  const connectionTestError = shallowRef('')
  const connectionTestStartedAt = shallowRef('')
  const connectionTestFinishedAt = shallowRef('')
  const connectionTestDurationMs = shallowRef<number | null>(null)
  const testingConnections = useIdSet<string>()
  const modelsRequest = useRequestState()
  const modelsRequestMode = shallowRef<'load' | 'refresh'>('load')
  const loadingConnectionTestModels = computed(() => modelsRequest.loading.value && modelsRequestMode.value === 'load')
  const refreshingConnectionTestModels = computed(() => modelsRequest.loading.value && modelsRequestMode.value === 'refresh')
  const connectionTestSelectedModel = shallowRef('')
  const connectionTestModelOptions = ref<ConnectionTestModelOption[]>([])
  const connectionTestBatchAccounts = shallowRef<Account[]>([])
  const connectionTestBatchActiveAccountId = shallowRef('')
  const connectionTestBatchResults = ref<Record<string, ConnectionTestResultSnapshot>>({})
  const connectionTestBatchRunning = shallowRef(false)
  const connectionTestStreamUrl = shallowRef<string>()
  const {
    data: connectionTestStreamMessage,
    error: connectionTestStreamError,
    eventSource: connectionTestEventSource,
    open: openConnectionTestEventSource,
    close: closeConnectionTestEventSource,
  } = useEventSource(connectionTestStreamUrl, [], {
    autoConnect: false,
    immediate: false,
    withCredentials: true,
    serializer: {
      read: raw => ({ raw }),
    },
  })

  let connectionTestStartedAtMs = 0
  let connectionTestRun: ConnectionTestRun | undefined
  const batchConnectionTestRuns = new Map<string, { source: EventSource, resolve: () => void }>()

  const connectionTestStatusView = computed(() => {
    if (connectionTestStatus.value === 'running') {
      return {
        label: t('accounts.connectionTest.testing'),
        description: t('accounts.connectionTest.runningDescription'),
        icon: Clock3,
        badge: 'bg-z-info-container text-z-info-on-container',
        iconClass: 'text-z-info',
      }
    }
    if (connectionTestStatus.value === 'success') {
      return {
        label: t('accounts.connectionTest.successTitle'),
        description: t('accounts.connectionTest.completedDescription'),
        icon: CheckCircle2,
        badge: 'bg-z-success-container text-z-success-on-container',
        iconClass: 'text-z-success',
      }
    }
    if (connectionTestStatus.value === 'error') {
      return {
        label: t('accounts.connectionTest.failed'),
        description: connectionTestLogs.value.at(-1)?.failureMessage,
        icon: XCircle,
        badge: 'bg-z-error-container text-z-error-on-container',
        iconClass: 'text-z-error',
      }
    }
    return {
      label: t('accounts.connectionTest.readyTitle'),
      description: t('accounts.connectionTest.readyDescription'),
      icon: Wifi,
      badge: 'bg-z-fill-quaternary text-z-text-secondary',
      iconClass: 'text-z-text-quaternary',
    }
  })

  function openConnectionTest(account: Account) {
    abortConnectionTest()
    testingAccount.value = account
    connectionTestSelectedModel.value = ''
    connectionTestInputText.value = 'hi'
    connectionTestModelOptions.value = []
    connectionTestBatchAccounts.value = []
    connectionTestBatchActiveAccountId.value = account.id
    connectionTestBatchResults.value = {}
    showConnectionTestModal.value = true
    resetConnectionTest()
    void loadConnectionTestModels(account)
  }

  function openBatchConnectionTest(accounts: Account[]) {
    if (accounts.length === 0)
      return
    abortConnectionTest()
    connectionTestBatchAccounts.value = [...accounts]
    connectionTestBatchActiveAccountId.value = accounts[0].id
    connectionTestBatchResults.value = {}
    testingAccount.value = accounts[0]
    connectionTestSelectedModel.value = ''
    connectionTestInputText.value = 'hi'
    connectionTestModelOptions.value = []
    showConnectionTestModal.value = true
    resetConnectionTest()
    void loadConnectionTestModels(accounts[0])
  }

  function resetConnectionTest() {
    connectionTestStatus.value = 'idle'
    connectionTestModel.value = ''
    connectionTestContent.value = ''
    connectionTestLogs.value = []
    connectionTestError.value = ''
    connectionTestStartedAt.value = ''
    connectionTestFinishedAt.value = ''
    connectionTestDurationMs.value = null
    connectionTestStartedAtMs = 0
  }

  function snapshotConnectionTest(): ConnectionTestResultSnapshot {
    return {
      status: connectionTestStatus.value,
      model: connectionTestModel.value,
      content: connectionTestContent.value,
      logs: connectionTestLogs.value.map(item => ({ ...item })),
      error: connectionTestError.value,
      startedAt: connectionTestStartedAt.value,
      finishedAt: connectionTestFinishedAt.value,
      durationMs: connectionTestDurationMs.value,
    }
  }

  function saveBatchResult(accountId = connectionTestBatchActiveAccountId.value) {
    if (!connectionTestBatchAccounts.value.length || !accountId)
      return
    const snapshot = snapshotConnectionTest()
    if (snapshot.status === 'idle' || snapshot.status === 'running')
      return
    connectionTestBatchResults.value = {
      ...connectionTestBatchResults.value,
      [accountId]: snapshot,
    }
  }

  function selectBatchAccount(accountId: string) {
    if (connectionTestBatchRunning.value || !connectionTestBatchAccounts.value.length)
      return
    const account = connectionTestBatchAccounts.value.find(item => item.id === accountId)
    const result = connectionTestBatchResults.value[accountId]
    if (!account || !result)
      return
    connectionTestBatchActiveAccountId.value = accountId
    testingAccount.value = account
    connectionTestStatus.value = result.status
    connectionTestModel.value = result.model
    connectionTestContent.value = result.content
    connectionTestLogs.value = result.logs.map(item => ({ ...item }))
    connectionTestError.value = result.error
    connectionTestStartedAt.value = result.startedAt
    connectionTestFinishedAt.value = result.finishedAt
    connectionTestDurationMs.value = result.durationMs
  }

  function formatConnectionTestDetail(value: unknown) {
    if (value === undefined || value === null || value === '')
      return ''
    if (typeof value === 'string')
      return value
    return JSON.stringify(value, null, 2)
  }

  function connectionTestRequestText(payload?: ConnectionTestRequestPayload) {
    const texts = (payload?.input ?? [])
      .flatMap(item => item.content ?? [])
      .filter(item => item.type === 'input_text' && item.text)
      .map(item => item.text)
    return texts.join('\n')
  }

  function connectionTestLogItem(
    key: string,
    text: string,
    tone: ConnectionTestLogTone = 'normal',
    detail?: unknown,
    event?: ConnectionTestTimestamp,
  ): ConnectionTestLog {
    return {
      key,
      time: event?.timeDisplay ?? '',
      text,
      tone,
      detail: formatConnectionTestDetail(detail),
    }
  }

  function snapshotBatchConnectionTest(state: BatchConnectionTestState): ConnectionTestResultSnapshot {
    return {
      status: state.status,
      model: state.model,
      content: state.content,
      logs: state.logs.map(item => ({ ...item })),
      error: state.error,
      startedAt: state.startedAt,
      finishedAt: state.finishedAt,
      durationMs: state.durationMs,
    }
  }

  function syncBatchConnectionTestState(state: BatchConnectionTestState) {
    if (connectionTestBatchActiveAccountId.value !== state.account.id)
      return
    testingAccount.value = state.account
    connectionTestStatus.value = state.status
    connectionTestModel.value = state.model
    connectionTestContent.value = state.content
    connectionTestLogs.value = state.logs.map(item => ({ ...item }))
    connectionTestError.value = state.error
    connectionTestStartedAt.value = state.startedAt
    connectionTestFinishedAt.value = state.finishedAt
    connectionTestDurationMs.value = state.durationMs
  }

  function appendBatchConnectionTestLog(
    state: BatchConnectionTestState,
    text: string,
    tone: ConnectionTestLogTone = 'normal',
    detail?: unknown,
    event?: ConnectionTestTimestamp,
  ) {
    state.logs = [
      ...state.logs,
      connectionTestLogItem(`${Date.now()}-${state.logs.length}`, text, tone, detail, event),
    ]
    syncBatchConnectionTestState(state)
  }

  function setBatchConnectionTestLog(
    state: BatchConnectionTestState,
    key: string,
    text: string,
    tone: ConnectionTestLogTone = 'normal',
    detail?: unknown,
    event?: ConnectionTestTimestamp,
  ) {
    const index = state.logs.findIndex(item => item.key === key)
    const next = connectionTestLogItem(key, text, tone, detail, event)
    if (index === -1) {
      state.logs = [...state.logs, next]
    }
    else {
      state.logs = state.logs.map((item, itemIndex) => {
        if (itemIndex === index)
          return { ...next, time: item.time }
        return item
      })
    }
    syncBatchConnectionTestState(state)
  }

  function finishBatchConnectionTest(state: BatchConnectionTestState, status: 'success' | 'error', event?: ConnectionTestTimestamp) {
    state.status = status
    state.finishedAt = event?.occurredAtDisplay ?? ''
    state.durationMs = clamp(performance.now() - state.startedAtMs, 0, Number.POSITIVE_INFINITY)
    syncBatchConnectionTestState(state)
  }

  function appendConnectionTestLog(
    text: string,
    tone: ConnectionTestLogTone = 'normal',
    detail?: unknown,
    event?: ConnectionTestTimestamp,
  ) {
    connectionTestLogs.value = [
      ...connectionTestLogs.value,
      connectionTestLogItem(`${Date.now()}-${connectionTestLogs.value.length}`, text, tone, detail, event),
    ]
  }

  function setConnectionTestLog(
    key: string,
    text: string,
    tone: ConnectionTestLogTone = 'normal',
    detail?: unknown,
    event?: ConnectionTestTimestamp,
  ) {
    const index = connectionTestLogs.value.findIndex(item => item.key === key)
    const next = connectionTestLogItem(key, text, tone, detail, event)
    if (index === -1) {
      connectionTestLogs.value = [...connectionTestLogs.value, next]
      return
    }
    connectionTestLogs.value = connectionTestLogs.value.map((item, itemIndex) =>
      itemIndex === index
        ? { ...next, time: item.time }
        : item,
    )
  }

  function finishConnectionTest(status: 'success' | 'error', event?: ConnectionTestTimestamp) {
    connectionTestStatus.value = status
    connectionTestFinishedAt.value = event?.occurredAtDisplay ?? ''
    connectionTestDurationMs.value = clamp(
      performance.now() - connectionTestStartedAtMs,
      0,
      Number.POSITIVE_INFINITY,
    )
  }

  function clearConnectionTestRun() {
    const run = connectionTestRun
    connectionTestRun = undefined
    closeConnectionTestEventSource()
    if (run) {
      testingConnections.remove(run.accountId)
      run.resolve()
    }
  }

  function failConnectionTest(message = t('accounts.connectionTest.errors.failed')) {
    if (connectionTestStatus.value === 'running') {
      recordConnectionTestFailure('failure', t('accounts.connectionTest.failed'), message)
    }
    clearConnectionTestRun()
  }

  function recordConnectionTestFailure(
    key: string,
    label: string,
    message: string,
    detail?: unknown,
    event?: ConnectionTestTimestamp,
  ) {
    connectionTestLogs.value.push({
      ...connectionTestLogItem(key, label, 'danger', detail, event),
      failureMessage: message,
    })
    finishConnectionTest('error', event)
  }

  function handleConnectionTestEvent(event: ConnectionTestEvent) {
    if (event.type === 'test_start') {
      connectionTestStartedAt.value = event.occurredAtDisplay
      connectionTestModel.value = event.model || connectionTestModel.value
      appendConnectionTestLog(t('accounts.connectionTest.starting', { value: connectionTestModel.value || t('accounts.connectionTest.errors.modelRequired') }), 'info', undefined, event)
      return
    }
    if (event.type === 'request') {
      setConnectionTestLog('request', t('accounts.connectionTest.events.request'), 'info', connectionTestRequestText(event.payload), event)
      return
    }
    if (event.type === 'status' && event.text) {
      appendConnectionTestLog(event.text, 'info', undefined, event)
      return
    }
    if (event.type === 'content' && event.text) {
      connectionTestContent.value += event.text
      setConnectionTestLog('response', t('accounts.connectionTest.events.response'), 'success', connectionTestContent.value, event)
      return
    }
    if (event.type === 'test_complete') {
      if (event.success) {
        if (!connectionTestContent.value) {
          setConnectionTestLog('response', t('accounts.connectionTest.events.completed'), 'success', t('accounts.connectionTest.emptyResponse'), event)
        }
        appendConnectionTestLog(t('accounts.connectionTest.testCompleted'), 'success', undefined, event)
        finishConnectionTest('success', event)
      }
      else {
        recordConnectionTestFailure(
          'test-complete-failure',
          t('accounts.connectionTest.failed'),
          t('accounts.connectionTest.errors.failed'),
          { error: event.error ?? null },
          event,
        )
      }
      clearConnectionTestRun()
      void options.reload()
      return
    }
    if (event.type === 'error') {
      recordConnectionTestFailure(
        `failure-${event.source || 'unknown'}`,
        connectionTestFailureLabel(event),
        connectionTestFailureText(event),
        connectionTestFailureDiagnostics(event),
        event,
      )
      clearConnectionTestRun()
      void options.reload()
    }
  }

  function abortBatchConnectionTests() {
    for (const [accountId, run] of batchConnectionTestRuns) {
      run.source.close()
      run.resolve()
      testingConnections.remove(accountId)
    }
    batchConnectionTestRuns.clear()
  }

  function abortConnectionTest() {
    clearConnectionTestRun()
    abortBatchConnectionTests()
  }

  async function loadConnectionTestModels(account = testingAccount.value, refresh = false) {
    if (!account?.id || !showConnectionTestModal.value || account.id !== testingAccount.value?.id)
      return
    // 初次查询与主动刷新属于同一弹窗会话，旧请求不得覆盖新账号或新一轮查询。
    const requestId = modelsRequest.start()
    modelsRequestMode.value = refresh ? 'refresh' : 'load'
    connectionTestError.value = ''
    try {
      const result = await (refresh ? refreshAccountModels : getAccountModels)(
        { accountId: account.id },
        { signal: modelsRequest.signal },
      )
      if (!modelsRequest.isCurrent(requestId))
        return
      applyConnectionTestModels(result.models, account, refresh)
      if (refresh) {
        ZNotification.success({
          message: t('accounts.connectionTest.modelsRefreshed', { count: result.models.length }),
        })
      }
      else if (!connectionTestSelectedModel.value) {
        connectionTestError.value = t('accounts.connectionTest.noModelsAvailable')
      }
    }
    catch (error: unknown) {
      if (!modelsRequest.isCurrent(requestId))
        return
      connectionTestError.value = errorMessage(error)
      if (!refresh)
        applyConnectionTestModels([], account)
    }
    finally {
      modelsRequest.finish(requestId)
    }
  }

  function applyConnectionTestModels(catalog: AccountModelsResponse['models'], account: Account, preserveSelection = false) {
    const previousSelection = preserveSelection ? connectionTestSelectedModel.value : ''
    const labels = new Map(catalog.map(model => [model.id, model.label || model.id]))
    if (account.modelAccess.mode === 'allowlist') {
      for (const id of account.modelAccess.models) {
        if (!labels.has(id))
          labels.set(id, id)
      }
    }
    connectionTestModelOptions.value = Array.from(labels, ([value, label]) => ({ value, label }))
    connectionTestSelectedModel.value = labels.has(previousSelection)
      ? previousSelection
      : connectionTestModelOptions.value[0]?.value || ''
  }

  async function handleRefreshConnectionTestModels(account = testingAccount.value) {
    if (modelsRequest.loading.value)
      return
    await loadConnectionTestModels(account, true)
  }

  async function runConnectionTest(account: Account, inputText: string) {
    if (!account?.id)
      return
    if (!connectionTestSelectedModel.value) {
      connectionTestError.value = t('accounts.connectionTest.errors.modelRequired')
      return
    }
    if (testingConnections.has(account.id))
      return
    abortConnectionTest()
    connectionTestStatus.value = 'running'
    connectionTestModel.value = ''
    connectionTestContent.value = ''
    connectionTestLogs.value = []
    connectionTestError.value = ''
    connectionTestDurationMs.value = null
    connectionTestModel.value = connectionTestSelectedModel.value
    connectionTestStartedAtMs = performance.now()
    connectionTestStartedAt.value = ''
    connectionTestFinishedAt.value = ''
    testingConnections.add(account.id)
    try {
      await withMinimumDuration(
        () =>
          new Promise<void>((resolve) => {
            connectionTestRun = {
              accountId: account.id,
              resolve,
            }
            const params = new URLSearchParams({
              accountId: account.id,
              modelId: connectionTestSelectedModel.value,
              inputText,
            })
            connectionTestStreamUrl.value
              = `${API_BASE_URL}/api/admin/accounts/connection-test?${params}`
            openConnectionTestEventSource()
            if (!connectionTestEventSource.value)
              failConnectionTest(t('accounts.connectionTest.errors.browserUnsupported'))
          }),
      )
      if (connectionTestStatus.value === 'running') {
        recordConnectionTestFailure('failure', t('accounts.connectionTest.failed'), t('accounts.connectionTest.errors.missingCompletion'))
      }
    }
    catch (error: unknown) {
      recordConnectionTestFailure('failure', t('accounts.connectionTest.failed'), errorMessage(error, t('accounts.connectionTest.errors.failed')))
    }
    finally {
      clearConnectionTestRun()
      saveBatchResult(account.id)
    }
  }

  async function runBatchConnectionTest(account: Account, inputText: string, model: string) {
    const state: BatchConnectionTestState = {
      account,
      model,
      status: 'running',
      content: '',
      logs: [],
      error: '',
      startedAt: '',
      finishedAt: '',
      durationMs: null,
      startedAtMs: performance.now(),
    }
    testingConnections.add(account.id)
    syncBatchConnectionTestState(state)

    try {
      await withMinimumDuration(
        () => new Promise<void>((resolve) => {
          let settled = false
          const settle = () => {
            if (settled)
              return
            settled = true
            state.source?.close()
            batchConnectionTestRuns.delete(account.id)
            testingConnections.remove(account.id)
            if (state.status !== 'idle' && state.status !== 'running') {
              connectionTestBatchResults.value = {
                ...connectionTestBatchResults.value,
                [account.id]: snapshotBatchConnectionTest(state),
              }
            }
            syncBatchConnectionTestState(state)
            resolve()
          }
          const fail = (
            message: string,
            event?: ConnectionTestTimestamp,
            detail?: unknown,
            label = t('accounts.connectionTest.failed'),
          ) => {
            state.error = message
            setBatchConnectionTestLog(state, 'failure', `${label}：${message}`, 'danger', detail, event)
            finishBatchConnectionTest(state, 'error', event)
            settle()
          }
          if (typeof EventSource === 'undefined') {
            fail(t('accounts.connectionTest.errors.browserUnsupported'))
            return
          }
          const params = new URLSearchParams({
            accountId: account.id,
            modelId: model,
            inputText,
          })
          const source = new EventSource(
            `${API_BASE_URL}/api/admin/accounts/connection-test?${params}`,
            { withCredentials: true },
          )
          state.source = source
          batchConnectionTestRuns.set(account.id, { source, resolve })
          source.onmessage = (message) => {
            if (settled)
              return
            try {
              const event = parseConnectionTestEvent(message.data)
              if (!event)
                return
              if (event.type === 'test_start') {
                state.startedAt = event.occurredAtDisplay
                state.model = event.model || state.model
                appendBatchConnectionTestLog(state, t('accounts.connectionTest.starting', { value: state.model }), 'info', undefined, event)
              }
              else if (event.type === 'request') {
                setBatchConnectionTestLog(state, 'request', t('accounts.connectionTest.events.request'), 'info', connectionTestRequestText(event.payload), event)
              }
              else if (event.type === 'status' && event.text) {
                appendBatchConnectionTestLog(state, event.text, 'info', undefined, event)
              }
              else if (event.type === 'content' && event.text) {
                state.content += event.text
                setBatchConnectionTestLog(state, 'response', t('accounts.connectionTest.events.response'), 'success', state.content, event)
              }
              else if (event.type === 'test_complete') {
                if (event.success) {
                  if (!state.content) {
                    setBatchConnectionTestLog(state, 'response', t('accounts.connectionTest.events.completed'), 'success', t('accounts.connectionTest.emptyResponse'), event)
                  }
                  appendBatchConnectionTestLog(state, t('accounts.connectionTest.testCompleted'), 'success', undefined, event)
                  finishBatchConnectionTest(state, 'success', event)
                  settle()
                }
                else {
                  fail(t('accounts.connectionTest.errors.failed'), event, { error: event.error ?? null })
                }
              }
              else if (event.type === 'error') {
                fail(
                  connectionTestFailureText(event),
                  event,
                  connectionTestFailureDiagnostics(event),
                  connectionTestFailureLabel(event),
                )
              }
            }
            catch {
              fail(t('accounts.connectionTest.errors.invalidResponse'))
            }
          }
          source.onerror = () => {
            if (!settled)
              fail(t('accounts.connectionTest.errors.disconnected'))
          }
        }),
      )
    }
    catch (error: unknown) {
      state.error = errorMessage(error, t('accounts.connectionTest.errors.failed'))
      finishBatchConnectionTest(state, 'error')
      connectionTestBatchResults.value = {
        ...connectionTestBatchResults.value,
        [account.id]: snapshotBatchConnectionTest(state),
      }
      syncBatchConnectionTestState(state)
    }
    finally {
      state.source?.close()
      batchConnectionTestRuns.delete(account.id)
      testingConnections.remove(account.id)
    }
  }

  async function handleTestConnection(account = testingAccount.value) {
    if (!account?.id)
      return
    if (!connectionTestBatchAccounts.value.length) {
      await runConnectionTest(account, connectionTestInputText.value)
      return
    }
    if (connectionTestBatchRunning.value)
      return
    connectionTestBatchRunning.value = true
    connectionTestBatchResults.value = {}
    connectionTestBatchActiveAccountId.value = connectionTestBatchAccounts.value[0].id
    testingAccount.value = connectionTestBatchAccounts.value[0]
    resetConnectionTest()
    const model = connectionTestSelectedModel.value
    const inputText = connectionTestInputText.value
    await Promise.all(
      connectionTestBatchAccounts.value.map(batchAccount =>
        runBatchConnectionTest(batchAccount, inputText, model),
      ),
    )
    connectionTestBatchRunning.value = false
  }

  watch(connectionTestStreamMessage, (message) => {
    if (!message?.raw || !connectionTestRun)
      return
    try {
      const event = parseConnectionTestEvent(message.raw)
      if (event)
        handleConnectionTestEvent(event)
    }
    catch {
      failConnectionTest(t('accounts.connectionTest.errors.invalidResponse'))
    }
  })

  watch(connectionTestStreamError, (error) => {
    if (error && connectionTestRun)
      failConnectionTest(t('accounts.connectionTest.errors.disconnected'))
  })

  watch([
    connectionTestStatus,
    connectionTestModel,
    connectionTestContent,
    connectionTestLogs,
    connectionTestError,
    connectionTestStartedAt,
    connectionTestFinishedAt,
    connectionTestDurationMs,
  ], () => saveBatchResult(), { deep: true })

  watch([
    showConnectionTestModal,
    () => testingAccount.value?.id,
  ], ([open]) => {
    modelsRequest.invalidate({ resetLoading: open })
    if (!open) {
      abortConnectionTest()
    }
  }, { flush: 'sync' })

  onBeforeUnmount(() => {
    abortConnectionTest()
  })

  return {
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
    testingConnectionIds: testingConnections.ids,
    loadingConnectionTestModels,
    refreshingConnectionTestModels,
    connectionTestSelectedModel,
    connectionTestModelOptions,
    connectionTestStatusView,
    openConnectionTest,
    openBatchConnectionTest,
    connectionTestBatchAccounts,
    connectionTestBatchActiveAccountId,
    connectionTestBatchResults,
    connectionTestBatchRunning,
    selectBatchAccount,
    handleRefreshConnectionTestModels,
    handleTestConnection,
  }
}
