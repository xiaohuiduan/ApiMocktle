import { useCallback } from 'react'

import { Input } from 'antd'
import { useCompositionInput } from 'foxact/use-composition-input'
import { SearchIcon } from 'lucide-react'

import { useMenuHelpersContext } from '@/contexts/menu-helpers'
import { useStyles } from '@/hooks/useStyle'

import { css } from '@emotion/css'

export function InputSearch() {
  const { menuSearchWord, setMenuSearchWord } = useMenuHelpersContext()

  const inputProps = useCompositionInput(
    useCallback(
      (value) => {
        setMenuSearchWord?.(value)
      },
      [setMenuSearchWord],
    ),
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
      {/* 受控：组件重新挂载后仍与 menuSearchWord 保持一致 */}
      <Input
        {...inputProps}
        allowClear
        prefix={<SearchIcon size={14} />}
        value={menuSearchWord ?? ''}
        variant="borderless"
      />
    </div>
  )
}
