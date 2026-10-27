/**
 * 轻量且精确的标准 5 字段 Cron 表达式解析与下一次执行时间计算工具
 * 格式: [分] [时] [日] [月] [周]
 * 范围:
 *  - 分 (minute): 0-59
 *  - 时 (hour): 0-23
 *  - 日 (day-of-month): 1-31
 *  - 月 (month): 1-12
 *  - 周 (day-of-week): 0-7 (0 和 7 均代表周日, 1-6 代表周一至周六)
 */

export interface ParsedCron {
  minutes: Set<number>
  hours: Set<number>
  daysOfMonth: Set<number>
  months: Set<number>
  daysOfWeek: Set<number>
  isDomWildcard: boolean
  isDowWildcard: boolean
}

function parseField(field: string, min: number, max: number, isDow = false): Set<number> | null {
  const result = new Set<number>()
  const parts = field.split(',')

  for (const part of parts) {
    const trimmed = part.trim()
    if (!trimmed)
      return null

    // 情况 1: * 或 */step
    if (trimmed === '*') {
      for (let i = min; i <= max; i++) {
        result.add(isDow && i === 7 ? 0 : i)
      }
      continue
    }

    if (trimmed.startsWith('*/')) {
      const stepStr = trimmed.slice(2)
      const step = Number.parseInt(stepStr, 10)
      if (Number.isNaN(step) || step <= 0 || String(step) !== stepStr)
        return null
      for (let i = min; i <= max; i += step) {
        result.add(isDow && i === 7 ? 0 : i)
      }
      continue
    }

    // 情况 2: start-end 或 start-end/step
    const rangeMatch = trimmed.match(/^(\d+)-(\d+)(?:\/(\d+))?$/)
    if (rangeMatch) {
      const start = Number.parseInt(rangeMatch[1], 10)
      const end = Number.parseInt(rangeMatch[2], 10)
      const step = rangeMatch[3] ? Number.parseInt(rangeMatch[3], 10) : 1

      if (Number.isNaN(start) || Number.isNaN(end) || Number.isNaN(step) || step <= 0)
        return null
      if (start < min || end > max || start > end)
        return null

      for (let i = start; i <= end; i += step) {
        result.add(isDow && i === 7 ? 0 : i)
      }
      continue
    }

    // 情况 3: 单个数字
    const num = Number.parseInt(trimmed, 10)
    if (Number.isNaN(num) || String(num) !== trimmed)
      return null
    if (num < min || num > max)
      return null
    result.add(isDow && num === 7 ? 0 : num)
  }

  return result.size > 0 ? result : null
}

/**
 * 解析 5 字段 Cron 表达式
 */
export function parseCron(cronExpr: string): ParsedCron | null {
  if (!cronExpr || typeof cronExpr !== 'string')
    return null
  const parts = cronExpr.trim().split(/\s+/)
  if (parts.length !== 5)
    return null

  const minutes = parseField(parts[0], 0, 59)
  const hours = parseField(parts[1], 0, 23)
  const daysOfMonth = parseField(parts[2], 1, 31)
  const months = parseField(parts[3], 1, 12)
  const daysOfWeek = parseField(parts[4], 0, 7, true)

  if (!minutes || !hours || !daysOfMonth || !months || !daysOfWeek) {
    return null
  }

  return {
    minutes,
    hours,
    daysOfMonth,
    months,
    daysOfWeek,
    isDomWildcard: parts[2] === '*',
    isDowWildcard: parts[4] === '*',
  }
}

/**
 * 校验 Cron 表达式是否有效
 */
export function isValidCron(cronExpr: string): boolean {
  return parseCron(cronExpr) !== null
}

/**
 * 获取 Cron 表达式在指定时间点之后的下一次执行时间
 */
export function getNextCronRun(cronExpr: string, fromDate: Date = new Date()): Date | null {
  const parsed = parseCron(cronExpr)
  if (!parsed)
    return null

  const next = new Date(fromDate.getTime())
  // 秒与毫秒归零，从下一整分钟开始推导
  next.setSeconds(0, 0)
  next.setMinutes(next.getMinutes() + 1)

  // 设定上限为未来 5 年（防止无解的死循环）
  const limitTime = fromDate.getTime() + 5 * 366 * 24 * 3600 * 1000

  while (next.getTime() <= limitTime) {
    const month = next.getMonth() + 1
    if (!parsed.months.has(month)) {
      next.setMonth(next.getMonth() + 1, 1)
      next.setHours(0, 0, 0, 0)
      continue
    }

    const dom = next.getDate()
    const dow = next.getDay()

    let dayMatch = false
    if (parsed.isDomWildcard && parsed.isDowWildcard) {
      dayMatch = true
    }
    else if (parsed.isDomWildcard) {
      dayMatch = parsed.daysOfWeek.has(dow)
    }
    else if (parsed.isDowWildcard) {
      dayMatch = parsed.daysOfMonth.has(dom)
    }
    else {
      dayMatch = parsed.daysOfMonth.has(dom) || parsed.daysOfWeek.has(dow)
    }

    if (!dayMatch) {
      next.setDate(next.getDate() + 1)
      next.setHours(0, 0, 0, 0)
      continue
    }

    const hour = next.getHours()
    if (!parsed.hours.has(hour)) {
      next.setHours(next.getHours() + 1, 0, 0, 0)
      continue
    }

    const minute = next.getMinutes()
    if (!parsed.minutes.has(minute)) {
      next.setMinutes(next.getMinutes() + 1)
      continue
    }

    return next
  }

  return null
}

/**
 * 格式化下一次执行时间及相对倒计时文本
 */
export function formatCronNextRun(cronExpr: string, fromDate: Date = new Date()): { dateText: string, countdownText: string } | null {
  const next = getNextCronRun(cronExpr, fromDate)
  if (!next)
    return null

  const y = next.getFullYear()
  const m = String(next.getMonth() + 1).padStart(2, '0')
  const d = String(next.getDate()).padStart(2, '0')
  const hh = String(next.getHours()).padStart(2, '0')
  const mm = String(next.getMinutes()).padStart(2, '0')
  const ss = String(next.getSeconds()).padStart(2, '0')
  const dateText = `${y}-${m}-${d} ${hh}:${mm}:${ss}`

  const diffSec = Math.max(0, Math.ceil((next.getTime() - fromDate.getTime()) / 1000))
  let countdownText = ''
  const hours = Math.floor(diffSec / 3600)
  const minutes = Math.floor((diffSec % 3600) / 60)
  const seconds = diffSec % 60
  if (hours > 0) {
    countdownText = `${hours}小时${minutes}分钟`
  }
  else if (minutes > 0) {
    countdownText = `${minutes}分钟${seconds}秒`
  }
  else {
    countdownText = `${seconds}秒`
  }

  return { dateText, countdownText }
}
