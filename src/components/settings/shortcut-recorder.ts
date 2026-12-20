import type { TFunction } from 'i18next'

export interface ShortcutKeyEvent {
  code: string
  ctrlKey: boolean
  altKey: boolean
  shiftKey: boolean
  metaKey: boolean
}

export type ShortcutBuildRejection
  = 'modifier_only'
    | 'missing_modifier'
    | 'meta_not_allowed'
    | 'forbidden'
    | 'unsupported_key'

export type ShortcutBuildResult
  = { ok: true, accelerator: string }
    | { ok: false, reason: ShortcutBuildRejection }

const MODIFIER_CODES = new Set([
  'ControlLeft',
  'ControlRight',
  'AltLeft',
  'AltRight',
  'ShiftLeft',
  'ShiftRight',
  'MetaLeft',
  'MetaRight',
])

// 与后端 validate_shortcut() 保持一致：Ctrl+S 是现有保存键，其余是常用编辑组合。
const RESERVED_CONTROL_CODES = new Set(['KeyS', 'KeyC', 'KeyV', 'KeyX', 'KeyA', 'KeyZ', 'KeyY'])

const BACKEND_ERROR_CODES = new Set([
  'invalid_hotkey',
  'hotkey_in_use',
  'persist_failed',
  'restore_failed',
  'capture_failed',
])

export function isModifierCode(code: string): boolean {
  return MODIFIER_CODES.has(code)
}

function isSupportedMainKey(code: string): boolean {
  return /^Key[A-Z]$/.test(code)
    || /^Digit[0-9]$/.test(code)
    || /^F([1-9]|1[0-9]|2[0-4])$/.test(code)
    || code === 'Space'
    || code === 'ArrowUp'
    || code === 'ArrowDown'
    || code === 'ArrowLeft'
    || code === 'ArrowRight'
}

/**
 * 把一次 keydown 事件转换成后端接受的加速器字符串。
 *
 * 用 KeyboardEvent.code（物理按键）而不是 event.key：不受大小写、输入法与
 * 键盘布局产生的字符影响。修饰键顺序固定，后端解析后生成统一展示标签。
 */
export function buildAccelerator(event: ShortcutKeyEvent): ShortcutBuildResult {
  if (isModifierCode(event.code)) {
    return { ok: false, reason: 'modifier_only' }
  }

  if (event.metaKey) {
    return { ok: false, reason: 'meta_not_allowed' }
  }

  if (!event.ctrlKey && !event.altKey) {
    return { ok: false, reason: 'missing_modifier' }
  }

  if (!isSupportedMainKey(event.code)) {
    return { ok: false, reason: 'unsupported_key' }
  }

  if (event.ctrlKey && !event.altKey && !event.shiftKey && RESERVED_CONTROL_CODES.has(event.code)) {
    return { ok: false, reason: 'forbidden' }
  }

  const modifiers: string[] = []

  if (event.ctrlKey) {
    modifiers.push('Control')
  }

  if (event.altKey) {
    modifiers.push('Alt')
  }

  if (event.shiftKey) {
    modifiers.push('Shift')
  }

  return { ok: true, accelerator: `${modifiers.join('+')}+${event.code}` }
}

/** 从 api() 抛出的 Error 中提取稳定错误码；未知错误统一落到 unknown。 */
export function hotkeyErrorCode(error: unknown): string {
  const message = error instanceof Error ? error.message : typeof error === 'string' ? error : ''

  return BACKEND_ERROR_CODES.has(message) ? message : 'unknown'
}

/** 把后端错误码或前端本地校验错误映射为当前语言文案。显式 switch 保持 i18n 键可静态校验。 */
export function hotkeyErrorMessage(t: TFunction, code: string | null | undefined): string {
  switch (code) {
    case 'invalid_hotkey':
      return t('settings.shortcuts.errors.invalidHotkey')

    case 'hotkey_in_use':
      return t('settings.shortcuts.errors.hotkeyInUse')

    case 'persist_failed':
      return t('settings.shortcuts.errors.persistFailed')

    case 'restore_failed':
      return t('settings.shortcuts.errors.restoreFailed')

    case 'capture_failed':
      return t('settings.shortcuts.errors.captureFailed')

    case 'local_missing_modifier':
      return t('settings.shortcuts.errors.missingModifier')

    case 'local_meta_not_allowed':
      return t('settings.shortcuts.errors.metaNotAllowed')

    case 'local_forbidden':
      return t('settings.shortcuts.errors.forbidden')

    case 'local_unsupported_key':
      return t('settings.shortcuts.errors.unsupportedKey')

    default:
      return t('settings.shortcuts.errors.unknown')
  }
}
