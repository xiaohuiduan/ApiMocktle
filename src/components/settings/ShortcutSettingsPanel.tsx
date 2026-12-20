import { useCallback, useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'

import { Button, message, Tag, theme, Typography } from 'antd'

import { buildAccelerator, hotkeyErrorCode, hotkeyErrorMessage } from './shortcut-recorder'
import {
  applySummonHotkey,
  beginSummonHotkeyCapture,
  cancelSummonHotkeyCapture,
  getSummonHotkeyState,
  type SummonHotkeyState,
} from './summon-hotkey-api'

const DEFAULT_SHORTCUT = 'Ctrl+O'

export function ShortcutSettingsPanel(props: { active?: boolean }) {
  const { active = true } = props
  const { t } = useTranslation()
  const { token } = theme.useToken()
  const [msgApi, contextHolder] = message.useMessage()
  const [state, setState] = useState<SummonHotkeyState | null>(null)
  const [loading, setLoading] = useState(true)
  const [recording, setRecording] = useState(false)
  const [busy, setBusy] = useState(false)
  const [errorCode, setErrorCode] = useState<string | null>(null)
  const [hint, setHint] = useState<string | null>(null)
  const requestId = useRef(0)
  const recordingRef = useRef(false)
  const inFlightRef = useRef(false)

  // 初次挂载：读取运行期状态；若上次面板异常关闭留下录制态，先取消并恢复旧绑定。
  useEffect(() => {
    let alive = true

    const load = async () => {
      try {
        let snapshot = await getSummonHotkeyState()

        if (!alive) {
          return
        }

        if (snapshot.capturing) {
          snapshot = await cancelSummonHotkeyCapture()
        }

        if (alive) {
          setState(snapshot)
          setLoading(false)
        }
      }
      catch (error) {
        if (alive) {
          setErrorCode(hotkeyErrorCode(error))
          setLoading(false)
        }
      }
    }

    void load()

    return () => {
      alive = false
    }
  }, [])

  // 弹窗隐藏/组件卸载时若仍在录入，必须恢复旧绑定。
  useEffect(() => {
    return () => {
      requestId.current += 1
      inFlightRef.current = false

      if (recordingRef.current) {
        recordingRef.current = false
        void cancelSummonHotkeyCapture().catch(() => { /* 卸载路径无 UI 可提示 */ })
      }
    }
  }, [])

  const refreshAfterError = useCallback(async (request: number) => {
    try {
      const snapshot = await getSummonHotkeyState()

      if (request === requestId.current) {
        setState(snapshot)
      }
    }
    catch {
      // 保留已经显示的错误提示与上一次状态，不制造第二个错误。
    }
  }, [])

  const applyCandidate = useCallback(async (accelerator: string, restoredDefault: boolean) => {
    if (inFlightRef.current) {
      return
    }

    inFlightRef.current = true
    recordingRef.current = false
    setRecording(false)
    setHint(null)
    setErrorCode(null)
    setBusy(true)
    const request = ++requestId.current

    try {
      const snapshot = await applySummonHotkey(accelerator)

      if (request !== requestId.current) {
        return
      }

      setState(snapshot)

      if (restoredDefault) {
        msgApi.success(t('settings.shortcuts.restored', { shortcut: snapshot.shortcut }))
      }
      else {
        msgApi.success(t('settings.shortcuts.saved', { shortcut: snapshot.shortcut }))
      }
    }
    catch (error) {
      if (request !== requestId.current) {
        return
      }

      setErrorCode(hotkeyErrorCode(error))
      await refreshAfterError(request)
    }
    finally {
      if (request === requestId.current) {
        inFlightRef.current = false
        setBusy(false)
      }
    }
  }, [msgApi, refreshAfterError, t])

  const cancelRecording = useCallback(async () => {
    if (!recordingRef.current || inFlightRef.current) {
      return
    }

    inFlightRef.current = true
    recordingRef.current = false
    setRecording(false)
    setHint(null)
    setErrorCode(null)
    setBusy(true)
    const request = ++requestId.current

    try {
      const snapshot = await cancelSummonHotkeyCapture()

      if (request === requestId.current) {
        setState(snapshot)
      }
    }
    catch (error) {
      if (request === requestId.current) {
        setErrorCode(hotkeyErrorCode(error))
        await refreshAfterError(request)
      }
    }
    finally {
      if (request === requestId.current) {
        inFlightRef.current = false
        setBusy(false)
      }
    }
  }, [refreshAfterError])

  const handleBegin = useCallback(async () => {
    if (inFlightRef.current || recordingRef.current) {
      return
    }

    inFlightRef.current = true
    setBusy(true)
    setErrorCode(null)
    setHint(null)
    const request = ++requestId.current

    try {
      const snapshot = await beginSummonHotkeyCapture()

      if (request !== requestId.current) {
        return
      }

      setState(snapshot)

      if (snapshot.capturing) {
        recordingRef.current = true
        setRecording(true)
      }
    }
    catch (error) {
      if (request === requestId.current) {
        setErrorCode(hotkeyErrorCode(error))
        await refreshAfterError(request)
      }
    }
    finally {
      if (request === requestId.current) {
        inFlightRef.current = false
        setBusy(false)
      }
    }
  }, [refreshAfterError])

  const handleRestoreDefault = useCallback(() => {
    if (inFlightRef.current || recordingRef.current) {
      return
    }

    void applyCandidate(DEFAULT_SHORTCUT, true)
  }, [applyCandidate])

  // nice-modal 隐藏弹窗时组件仍保持挂载、antd Modal 默认也不卸载内容：
  // 必须显式感知 active=false 来取消录入，不能只依赖 unmount 清理。
  useEffect(() => {
    if (!active && recordingRef.current) {
      void cancelRecording()
    }
  }, [active, recording, cancelRecording])

  // 录入期间监听键盘；窗口失焦视为取消，避免旧绑定一直处于注销状态。
  useEffect(() => {
    if (!recording) {
      return
    }

    const onKeyDown = (event: KeyboardEvent) => {
      event.preventDefault()
      event.stopPropagation()

      if (event.key === 'Escape' && !event.ctrlKey && !event.altKey && !event.shiftKey && !event.metaKey) {
        void cancelRecording()

        return
      }

      const result = buildAccelerator({
        code: event.code,
        ctrlKey: event.ctrlKey,
        altKey: event.altKey,
        shiftKey: event.shiftKey,
        metaKey: event.metaKey,
      })

      if (!result.ok) {
        if (result.reason === 'modifier_only') {
          setHint(t('settings.shortcuts.modifierOnlyHint'))

          return
        }

        setHint(null)
        setErrorCode(`local_${result.reason}`)

        return
      }

      void applyCandidate(result.accelerator, false)
    }

    const onBlur = () => {
      void cancelRecording()
    }

    window.addEventListener('keydown', onKeyDown, true)
    window.addEventListener('blur', onBlur)

    return () => {
      window.removeEventListener('keydown', onKeyDown, true)
      window.removeEventListener('blur', onBlur)
    }
  }, [recording, applyCandidate, cancelRecording, t])

  const stateErrorCode = !recording && state && !state.registered ? state.errorCode : null
  const visibleErrorCode = errorCode ?? stateErrorCode
  const errorMessage = visibleErrorCode ? hotkeyErrorMessage(t, visibleErrorCode) : null
  const canRestore = !!state && !recording && !busy && !(state.shortcut === DEFAULT_SHORTCUT && state.registered)

  let statusText = t('settings.shortcuts.statusInactive')
  let statusColor = 'error'

  if (recording) {
    statusText = t('settings.shortcuts.statusCapturing')
    statusColor = 'processing'
  }
  else if (state?.registered) {
    statusText = t('settings.shortcuts.statusActive')
    statusColor = 'success'
  }

  return (
    <div className="max-w-xl" data-testid="summon-hotkey-settings">
      {contextHolder}
      <div className="space-y-5">
        <div>
          <Typography.Text className="block text-sm font-medium">{t('settings.shortcuts.title')}</Typography.Text>
          <Typography.Text className="mt-1 block text-sm" type="secondary">
            {t('settings.shortcuts.description')}
          </Typography.Text>
        </div>

        <div style={{ borderTop: `1px solid ${token.colorBorderSecondary}`, paddingTop: 20 }}>
          <Typography.Text className="block text-sm font-medium">{t('settings.shortcuts.currentLabel')}</Typography.Text>
          <div className="mt-3 flex flex-wrap items-center gap-3">
            {loading || !state
              ? <Typography.Text type="secondary">{t('settings.shortcuts.loading')}</Typography.Text>
              : (
                  <>
                    <kbd
                      data-testid="shortcut-summon-value"
                      style={{
                        border: `1px solid ${token.colorBorder}`,
                        background: token.colorFillQuaternary,
                        color: token.colorText,
                        borderRadius: token.borderRadiusSM,
                        padding: '4px 10px',
                        fontFamily: 'ui-monospace, SFMono-Regular, Consolas, monospace',
                        fontSize: 14,
                        fontWeight: 600,
                        minWidth: 64,
                        textAlign: 'center',
                      }}
                    >
                      {state.shortcut}
                    </kbd>
                    <span data-testid="shortcut-summon-status">
                      <Tag color={statusColor}>{statusText}</Tag>
                    </span>
                  </>
                )}
          </div>

          {recording && (
            <div
              className="mt-4"
              data-testid="shortcut-summon-recording"
              style={{
                border: `1px dashed ${token.colorBorderSecondary}`,
                background: token.colorFillQuaternary,
                borderRadius: token.borderRadius,
                padding: '10px 12px',
              }}
            >
              <Typography.Text className="block text-sm font-medium">{t('settings.shortcuts.recordingHint')}</Typography.Text>
              <Typography.Text className="mt-1 block text-sm" type="secondary">
                {hint ?? t('settings.shortcuts.recordingCancel')}
              </Typography.Text>
            </div>
          )}

          {errorMessage && (
            <div className="mt-3" data-testid="shortcut-summon-error">
              <Typography.Text type="danger">{errorMessage}</Typography.Text>
            </div>
          )}

          <div className="mt-4 flex flex-wrap items-center gap-3">
            <span data-testid="shortcut-summon-record">
              <Button
                disabled={loading || busy || recording || !state}
                onClick={() => void handleBegin()}
              >
                {t('settings.shortcuts.change')}
              </Button>
            </span>
            <span data-testid="shortcut-summon-reset">
              <Button disabled={!canRestore} onClick={handleRestoreDefault}>
                {t('settings.shortcuts.restoreDefault')}
              </Button>
            </span>
          </div>
          <Typography.Text className="mt-3 block text-sm" type="secondary">
            {t('settings.shortcuts.defaultHint')}
          </Typography.Text>
        </div>
      </div>
    </div>
  )
}
