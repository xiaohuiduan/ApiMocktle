import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { ShortcutSettingsPanel } from './ShortcutSettingsPanel'
import type { SummonHotkeyState } from './summon-hotkey-api'

const api = vi.hoisted(() => ({
  getSummonHotkeyState: vi.fn(),
  beginSummonHotkeyCapture: vi.fn(),
  applySummonHotkey: vi.fn(),
  cancelSummonHotkeyCapture: vi.fn(),
}))

vi.mock('./summon-hotkey-api', () => api)

const active: SummonHotkeyState = {
  shortcut: 'Ctrl+O',
  registered: true,
  capturing: false,
  errorCode: null,
}

let unmountCurrent: (() => void) | undefined

async function renderPanel() {
  const view = render(<ShortcutSettingsPanel />)
  unmountCurrent = view.unmount
  await screen.findByTestId('shortcut-summon-value')

  return view
}

describe('ShortcutSettingsPanel', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    api.getSummonHotkeyState.mockResolvedValue(active)
    api.beginSummonHotkeyCapture.mockResolvedValue({ ...active, registered: false, capturing: true })
    api.applySummonHotkey.mockResolvedValue({ ...active, shortcut: 'Ctrl+Alt+M' })
    api.cancelSummonHotkeyCapture.mockResolvedValue(active)
  })

  afterEach(() => {
    unmountCurrent?.()
    unmountCurrent = undefined
  })

  it('展示当前快捷键、状态与默认提示', async () => {
    await renderPanel()
    expect(screen.getByTestId('shortcut-summon-value').textContent).toBe('Ctrl+O')
    expect(screen.getByTestId('shortcut-summon-status').textContent).toContain('已生效')
    expect(screen.getByText('默认快捷键为 Ctrl+O，修改后立即生效。')).toBeTruthy()
  })

  it('点击修改后录入新组合并立即调用后端应用', async () => {
    await renderPanel()
    fireEvent.click(screen.getByRole('button', { name: /修\s*改/ }))

    expect(await screen.findByTestId('shortcut-summon-recording')).toBeTruthy()
    expect(screen.getByTestId('shortcut-summon-status').textContent).toContain('录入中')

    fireEvent.keyDown(window, { code: 'KeyM', key: 'm', ctrlKey: true, altKey: true })

    await waitFor(() => {
      expect(api.applySummonHotkey).toHaveBeenCalledWith('Control+Alt+KeyM')
    })
    await waitFor(() => {
      expect(screen.getByTestId('shortcut-summon-value').textContent).toBe('Ctrl+Alt+M')
    })
    expect(screen.queryByTestId('shortcut-summon-recording')).toBeNull()
  })

  it('录入时 Esc 取消并恢复旧绑定', async () => {
    await renderPanel()
    fireEvent.click(screen.getByRole('button', { name: /修\s*改/ }))
    await screen.findByTestId('shortcut-summon-recording')

    fireEvent.keyDown(window, { key: 'Escape', code: 'Escape' })

    await waitFor(() => {
      expect(api.cancelSummonHotkeyCapture).toHaveBeenCalledTimes(1)
    })
    expect(api.applySummonHotkey).not.toHaveBeenCalled()
    await waitFor(() => {
      expect(screen.queryByTestId('shortcut-summon-recording')).toBeNull()
    })
  })

  it('只按修饰键给出继续提示，不调用后端', async () => {
    await renderPanel()
    fireEvent.click(screen.getByRole('button', { name: /修\s*改/ }))
    await screen.findByTestId('shortcut-summon-recording')

    fireEvent.keyDown(window, { code: 'ShiftLeft', key: 'Shift', shiftKey: true })

    await waitFor(() => {
      expect(screen.getByTestId('shortcut-summon-recording').textContent).toContain('继续按下一个非修饰键')
    })
    expect(api.applySummonHotkey).not.toHaveBeenCalled()
  })

  it('拒绝被保留的 Ctrl+C 并继续停留在录入态', async () => {
    await renderPanel()
    fireEvent.click(screen.getByRole('button', { name: /修\s*改/ }))
    await screen.findByTestId('shortcut-summon-recording')

    fireEvent.keyDown(window, { code: 'KeyC', key: 'c', ctrlKey: true })

    await waitFor(() => {
      expect(screen.getByTestId('shortcut-summon-error').textContent).toContain('该组合不可用')
    })
    expect(api.applySummonHotkey).not.toHaveBeenCalled()
    expect(screen.getByTestId('shortcut-summon-recording')).toBeTruthy()
  })

  it('后端占用时展示本地化错误并刷新状态，旧绑定仍已生效', async () => {
    api.applySummonHotkey.mockRejectedValue(new Error('hotkey_in_use'))
    await renderPanel()
    fireEvent.click(screen.getByRole('button', { name: /修\s*改/ }))
    await screen.findByTestId('shortcut-summon-recording')

    fireEvent.keyDown(window, { code: 'KeyM', key: 'm', ctrlKey: true, altKey: true })

    await waitFor(() => {
      expect(screen.getByTestId('shortcut-summon-error').textContent).toContain('已被其它程序占用')
    })
    expect(screen.getByTestId('shortcut-summon-value').textContent).toBe('Ctrl+O')
    expect(screen.getByTestId('shortcut-summon-status').textContent).toContain('已生效')
  })

  it('恢复默认调用后端并更新展示', async () => {
    api.getSummonHotkeyState.mockResolvedValue({ ...active, shortcut: 'Ctrl+Alt+M' })
    api.applySummonHotkey.mockResolvedValue(active)
    await renderPanel()

    const reset = screen.getByRole('button', { name: '恢复默认' })
    expect(reset.hasAttribute('disabled')).toBe(false)
    fireEvent.click(reset)

    await waitFor(() => {
      expect(api.applySummonHotkey).toHaveBeenCalledWith('Ctrl+O')
    })
    await waitFor(() => {
      expect(screen.getByTestId('shortcut-summon-value').textContent).toBe('Ctrl+O')
    })
  })

  it('未生效状态展示错误与恢复默认入口', async () => {
    api.getSummonHotkeyState.mockResolvedValue({
      shortcut: 'Ctrl+O',
      registered: false,
      capturing: false,
      errorCode: 'hotkey_in_use',
    })
    await renderPanel()
    expect(screen.getByTestId('shortcut-summon-status').textContent).toContain('未生效')
    expect(screen.getByTestId('shortcut-summon-error').textContent).toContain('已被其它程序占用')
    expect(screen.getByRole('button', { name: '恢复默认' }).hasAttribute('disabled')).toBe(false)
  })

  it('组件卸载时取消仍在进行的录入', async () => {
    await renderPanel()
    fireEvent.click(screen.getByRole('button', { name: /修\s*改/ }))
    await screen.findByTestId('shortcut-summon-recording')

    unmountCurrent?.()
    unmountCurrent = undefined

    await waitFor(() => {
      expect(api.cancelSummonHotkeyCapture).toHaveBeenCalledTimes(1)
    })
  })

  it('设置弹窗隐藏（active=false）时也取消录入并恢复旧绑定', async () => {
    const view = await renderPanel()
    fireEvent.click(screen.getByRole('button', { name: /修\s*改/ }))
    await screen.findByTestId('shortcut-summon-recording')

    view.rerender(<ShortcutSettingsPanel active={false} />)

    await waitFor(() => {
      expect(api.cancelSummonHotkeyCapture).toHaveBeenCalledTimes(1)
    })
    expect(screen.queryByTestId('shortcut-summon-recording')).toBeNull()
  })
})
