import { type ChangeEvent, type CompositionEvent, useCallback, useEffect, useRef, useState } from 'react'

import { Input } from 'antd'
import { SearchIcon } from 'lucide-react'

import { useMenuHelpersContext } from '@/contexts/menu-helpers'
import { useStyles } from '@/hooks/useStyle'

import { css } from '@emotion/css'

export function InputSearch() {
  const { menuSearchWord, setMenuSearchWord } = useMenuHelpersContext()

  // 输入框用本地值渲染，避免组合输入期间受控值滞后触发 React 重置 DOM 值
  const [value, setValue] = useState(menuSearchWord ?? '')
  const composingRef = useRef(false)

  // 外部来源（清除搜索、重挂载恢复、切项目）更新搜索词时同步到输入框
  useEffect(() => {
    setValue(menuSearchWord ?? '')
  }, [menuSearchWord])

  const handleCompositionStart = useCallback(() => {
    composingRef.current = true
  }, [])

  const handleCompositionEnd = useCallback(
    (e: CompositionEvent<HTMLInputElement>) => {
      composingRef.current = false
      const next = e.currentTarget.value

      setValue(next)
      setMenuSearchWord?.(next)
    },
    [setMenuSearchWord],
  )

  const handleChange = useCallback(
    (e: ChangeEvent<HTMLInputElement>) => {
      const next = e.target.value

      setValue(next)

      // 组合输入中只更新显示值，不触发搜索；原生事件带布尔 isComposing 时以它为准，
      // 这样即使 compositionend 丢失也不会永久吞掉后续普通输入
      const nativeIsComposing = (e.nativeEvent as Partial<InputEvent>).isComposing
      const isComposing = typeof nativeIsComposing === 'boolean'
        ? nativeIsComposing
        : composingRef.current

      if (!isComposing) {
        setMenuSearchWord?.(next)
      }
    },
    [setMenuSearchWord],
  )

  const { styles } = useStyles(({ token }) => {
    const inputBox = css({
      borderRadius: token.borderRadius,
      border: `1px solid ${token.colorBorderSecondary}`,

      '&:hover': {
        borderColor: token.colorPrimary,
      },
    })

    return {
      inputBox,
    }
  })

  return (
    <div className={`flex-1 overflow-hidden transition-colors ${styles.inputBox}`}>
      <Input
        allowClear
        prefix={<SearchIcon size={14} />}
        value={value}
        variant="borderless"
        onChange={handleChange}
        onCompositionEnd={handleCompositionEnd}
        onCompositionStart={handleCompositionStart}
      />
    </div>
  )
}
