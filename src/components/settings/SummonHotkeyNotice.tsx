import { useEffect } from 'react'
import { useTranslation } from 'react-i18next'

import { message } from 'antd'

import { hotkeyErrorMessage } from './shortcut-recorder'
import { getSummonHotkeyState } from './summon-hotkey-api'

/**
 * 根壳只挂一次：启动后若保存的（或默认的）全局呼出键注册失败，给出非阻塞提示。
 * 真正的状态与改键入口在「设置 → 快捷键」面板里。
 */
export function SummonHotkeyNotice() {
  const { t } = useTranslation()

  useEffect(() => {
    let alive = true
    getSummonHotkeyState().then((state) => {
      if (!alive || state.registered || state.capturing || !state.errorCode) {
        return
      }

      message.warning({
        key: 'summon-hotkey-unavailable',
        content: t('settings.shortcuts.startupNotice', {
          shortcut: state.shortcut,
          reason: hotkeyErrorMessage(t, state.errorCode),
        }),
        duration: 8,
      })
    }).catch(() => { /* 非 Tauri 环境或后端不可用时静默 */ })

    return () => {
      alive = false
    }
  }, [t])

  return null
}
