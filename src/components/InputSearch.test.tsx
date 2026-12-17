import { render, screen } from '@testing-library/react'
import { describe, expect, it, vi } from 'vitest'

import { InputSearch } from '@/components/InputSearch'

import '@testing-library/jest-dom/vitest'

const state = vi.hoisted(() => ({
  menuSearchWord: undefined as string | undefined,
  setMenuSearchWord: vi.fn(),
}))

vi.mock('@/contexts/menu-helpers', () => ({
  useMenuHelpersContext: () => state,
}))

describe('InputSearch', () => {
  it('按 menuSearchWord 回填，重新挂载后不丢失', () => {
    state.menuSearchWord = 'user'
    const { unmount } = render(<InputSearch />)

    expect(screen.getByRole('textbox')).toHaveValue('user')

    unmount()
    render(<InputSearch />)

    expect(screen.getByRole('textbox')).toHaveValue('user')
  })
})
