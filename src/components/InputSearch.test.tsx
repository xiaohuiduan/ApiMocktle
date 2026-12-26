import { fireEvent, render, screen } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'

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
  beforeEach(() => {
    state.menuSearchWord = undefined
    state.setMenuSearchWord.mockClear()
  })

  it('按 menuSearchWord 回填，重新挂载后不丢失', () => {
    state.menuSearchWord = 'user'
    const { unmount } = render(<InputSearch />)

    expect(screen.getByRole('textbox')).toHaveValue('user')

    unmount()
    render(<InputSearch />)

    expect(screen.getByRole('textbox')).toHaveValue('user')
  })

  it('组合输入期间显示输入内容，结束后按最终值触发搜索', () => {
    render(<InputSearch />)
    const input = screen.getByRole('textbox')

    fireEvent.compositionStart(input)
    fireEvent.change(input, { target: { value: 'ni' } })
    expect(input).toHaveValue('ni')
    expect(state.setMenuSearchWord).not.toHaveBeenCalled()

    fireEvent.change(input, { target: { value: '你' } })
    fireEvent.compositionEnd(input, { target: { value: '你' } })
    expect(input).toHaveValue('你')
    expect(state.setMenuSearchWord).toHaveBeenLastCalledWith('你')
  })

  it('组合结束后普通输入照常触发搜索，不被残留组合状态吞掉', () => {
    render(<InputSearch />)
    const input = screen.getByRole('textbox')

    fireEvent.compositionStart(input)
    fireEvent.compositionEnd(input, { target: { value: '你' } })

    fireEvent.change(input, { target: { value: '你a' } })
    expect(input).toHaveValue('你a')
    expect(state.setMenuSearchWord).toHaveBeenLastCalledWith('你a')
  })
})
