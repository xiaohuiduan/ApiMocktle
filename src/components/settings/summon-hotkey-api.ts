import { api } from '@/api-client'

export interface SummonHotkeyState {
  /** 界面展示用标签，如 `Ctrl+O`。 */
  shortcut: string
  /** 当前绑定是否已成功注册到系统。 */
  registered: boolean
  /** 是否正在录入（当前绑定已临时注销）。 */
  capturing: boolean
  /** 稳定错误码，由前端按当前语言渲染。 */
  errorCode: string | null
}

export function getSummonHotkeyState(): Promise<SummonHotkeyState> {
  return api<SummonHotkeyState>('get_summon_hotkey_state')
}

export function beginSummonHotkeyCapture(): Promise<SummonHotkeyState> {
  return api<SummonHotkeyState>('begin_summon_hotkey_capture')
}

export function applySummonHotkey(accelerator: string): Promise<SummonHotkeyState> {
  return api<SummonHotkeyState>('apply_summon_hotkey', { accelerator })
}

export function cancelSummonHotkeyCapture(): Promise<SummonHotkeyState> {
  return api<SummonHotkeyState>('cancel_summon_hotkey_capture')
}
