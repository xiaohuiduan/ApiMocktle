import { describe, expect, it } from 'vitest'

import { buildAccelerator, hotkeyErrorCode, isModifierCode, type ShortcutKeyEvent } from './shortcut-recorder'

const base: ShortcutKeyEvent = {
  code: 'KeyO',
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  metaKey: false,
}

describe('shortcut-recorder', () => {
  it('Ctrl+O 生成后端接受的 Control+KeyO', () => {
    expect(buildAccelerator({ ...base, ctrlKey: true })).toEqual({
      ok: true,
      accelerator: 'Control+KeyO',
    })
  })

  it('修饰键按 Control、Alt、Shift 固定顺序输出', () => {
    expect(buildAccelerator({ ...base, code: 'KeyM', ctrlKey: true, altKey: true, shiftKey: true })).toEqual({
      ok: true,
      accelerator: 'Control+Alt+Shift+KeyM',
    })
    expect(buildAccelerator({ ...base, code: 'F8', altKey: true })).toEqual({
      ok: true,
      accelerator: 'Alt+F8',
    })
    expect(buildAccelerator({ ...base, code: 'ArrowUp', ctrlKey: true })).toEqual({
      ok: true,
      accelerator: 'Control+ArrowUp',
    })
  })

  it('只按修饰键时返回继续提示，不提交', () => {
    expect(isModifierCode('ShiftLeft')).toBe(true)
    expect(buildAccelerator({ ...base, code: 'ControlLeft', ctrlKey: true })).toEqual({
      ok: false,
      reason: 'modifier_only',
    })
  })

  it('拒绝没有 Ctrl/Alt、含 Win 或不受支持的主键', () => {
    expect(buildAccelerator({ ...base, shiftKey: true })).toEqual({
      ok: false,
      reason: 'missing_modifier',
    })
    expect(buildAccelerator({ ...base, ctrlKey: true, metaKey: true })).toEqual({
      ok: false,
      reason: 'meta_not_allowed',
    })
    expect(buildAccelerator({ ...base, code: 'Escape', ctrlKey: true })).toEqual({
      ok: false,
      reason: 'unsupported_key',
    })
    expect(buildAccelerator({ ...base, code: 'F25', ctrlKey: true })).toEqual({
      ok: false,
      reason: 'unsupported_key',
    })
  })

  it('保留 Ctrl+S 与常见编辑组合，但允许叠加 Shift', () => {
    for (const code of ['KeyS', 'KeyC', 'KeyV', 'KeyX', 'KeyA', 'KeyZ', 'KeyY']) {
      expect(buildAccelerator({ ...base, code, ctrlKey: true })).toEqual({
        ok: false,
        reason: 'forbidden',
      })
    }

    expect(buildAccelerator({ ...base, code: 'KeyS', ctrlKey: true, shiftKey: true })).toEqual({
      ok: true,
      accelerator: 'Control+Shift+KeyS',
    })
  })

  it('能从 api 错误中提取稳定错误码，未知错误映射为 unknown', () => {
    expect(hotkeyErrorCode(new Error('hotkey_in_use'))).toBe('hotkey_in_use')
    expect(hotkeyErrorCode(new Error('persist_failed'))).toBe('persist_failed')
    expect(hotkeyErrorCode(new Error('一些底层错误'))).toBe('unknown')
    expect(hotkeyErrorCode(null)).toBe('unknown')
  })
})
