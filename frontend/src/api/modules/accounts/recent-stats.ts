import type { RequestOptions } from '../../request'
import request from '../../request'

export interface AccountRecentStats {
  errorCount: number
  requestCount: number
  totalTokens: number
  avgFirstTokenMs: number | null
  cacheRate: number
}

export interface AccountRecentStatsResponse {
  minutes: number
  stats: Record<string, AccountRecentStats>
}

export function getAccountRecentStats(data: { minutes?: number }, options: RequestOptions = {}) {
  return request<AccountRecentStatsResponse>({
    url: '/api/admin/accounts/recent-stats',
    method: 'GET',
    params: data,
    ...options,
  })
}
