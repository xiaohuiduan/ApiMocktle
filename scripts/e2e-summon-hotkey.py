#!/usr/bin/env python
"""真实窗口验证：全局呼出快捷键（Windows，Win32 SendInput + Tk 前台目标窗口）。

前置构建（必须在 main 分支，带 portable 以便数据落在临时目录）：
    pnpm exec tauri build --debug --no-bundle --features portable

运行：
    python scripts/e2e-summon-hotkey.py
    python scripts/e2e-summon-hotkey.py --exe path/to/apimocktle.exe

脚本把 exe 复制到新的临时目录（数据只写入 <exe>/data），不读写真实 AppData。
覆盖：默认 Ctrl+O 从其它应用呼出 / 再按最小化到任务栏 / 再按恢复；
退出后 Ctrl+O 不启动应用；重启后读取并生效持久化的自定义 Ctrl+Alt+M。
设置界面改键、恢复默认、冲突提示等交互由前端单测及真实 WebView2 操作另行验证。
"""
from __future__ import annotations

import argparse
import ctypes
import ctypes.wintypes as wt
import json
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile
import time
import tkinter as tk

if sys.platform != 'win32':
    raise SystemExit('本脚本仅支持 Windows（需要 Win32 SendInput 与 Tk）。')

user32 = ctypes.WinDLL('user32', use_last_error=True)
kernel32 = ctypes.WinDLL('kernel32', use_last_error=True)
ULONG_PTR = ctypes.c_size_t
EnumWindowsProc = ctypes.WINFUNCTYPE(ctypes.c_bool, wt.HWND, wt.LPARAM)


class KEYBDINPUT(ctypes.Structure):
    _fields_ = [('wVk', wt.WORD), ('wScan', wt.WORD), ('dwFlags', wt.DWORD), ('time', wt.DWORD), ('dwExtraInfo', ULONG_PTR)]


class MOUSEINPUT(ctypes.Structure):
    _fields_ = [('dx', wt.LONG), ('dy', wt.LONG), ('mouseData', wt.DWORD), ('dwFlags', wt.DWORD), ('time', wt.DWORD), ('dwExtraInfo', ULONG_PTR)]


class HARDWAREINPUT(ctypes.Structure):
    _fields_ = [('uMsg', wt.DWORD), ('wParamL', wt.WORD), ('wParamH', wt.WORD)]


class INPUTUNION(ctypes.Union):
    _fields_ = [('mi', MOUSEINPUT), ('ki', KEYBDINPUT), ('hi', HARDWAREINPUT)]


class INPUT(ctypes.Structure):
    _anonymous_ = ('u',)
    _fields_ = [('type', wt.DWORD), ('u', INPUTUNION)]


user32.SendInput.argtypes = [wt.UINT, ctypes.POINTER(INPUT), ctypes.c_int]
user32.SendInput.restype = wt.UINT
user32.GetWindowThreadProcessId.argtypes = [wt.HWND, ctypes.POINTER(wt.DWORD)]
user32.GetWindowThreadProcessId.restype = wt.DWORD
user32.GetForegroundWindow.restype = wt.HWND
user32.GetAncestor.argtypes = [wt.HWND, wt.UINT]
user32.GetAncestor.restype = wt.HWND
user32.GetWindowTextLengthW.argtypes = [wt.HWND]
user32.GetWindowTextW.argtypes = [wt.HWND, wt.LPWSTR, ctypes.c_int]
user32.IsWindowVisible.argtypes = [wt.HWND]
user32.IsIconic.argtypes = [wt.HWND]
user32.IsWindow.argtypes = [wt.HWND]
user32.SetForegroundWindow.argtypes = [wt.HWND]
user32.BringWindowToTop.argtypes = [wt.HWND]
user32.ShowWindow.argtypes = [wt.HWND, ctypes.c_int]
user32.SetCursorPos.argtypes = [ctypes.c_int, ctypes.c_int]
user32.GetWindowRect.argtypes = [wt.HWND, ctypes.POINTER(wt.RECT)]
user32.PostMessageW.argtypes = [wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM]
user32.EnumWindows.argtypes = [EnumWindowsProc, wt.LPARAM]
kernel32.OpenProcess.argtypes = [wt.DWORD, wt.BOOL, wt.DWORD]
kernel32.OpenProcess.restype = wt.HANDLE
kernel32.WaitForSingleObject.argtypes = [wt.HANDLE, wt.DWORD]
kernel32.TerminateProcess.argtypes = [wt.HANDLE, wt.UINT]
kernel32.CloseHandle.argtypes = [wt.HANDLE]

INPUT_KEYBOARD = 1
KEYEVENTF_KEYUP = 0x0002
VK_CONTROL = 0x11
VK_MENU = 0x12
VK_O = 0x4F
VK_M = 0x4D
WM_CLOSE = 0x0010
SYNCHRONIZE = 0x00100000
PROCESS_TERMINATE = 0x0001


def window_title(hwnd: int) -> str:
    n = user32.GetWindowTextLengthW(hwnd)
    buf = ctypes.create_unicode_buffer(n + 1)
    user32.GetWindowTextW(hwnd, buf, n + 1)
    return buf.value


def windows_for_pid(pid: int):
    found = []

    def callback(hwnd, _lparam):
        proc = wt.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(proc))
        if proc.value == pid:
            found.append((int(hwnd), window_title(hwnd), bool(user32.IsWindowVisible(hwnd)), bool(user32.IsIconic(hwnd))))
        return True

    user32.EnumWindows(EnumWindowsProc(callback), 0)
    return found


def main_window(pid: int):
    for hwnd, title, visible, _iconic in windows_for_pid(pid):
        if visible and title.startswith('ApiMocktle'):
            return hwnd
    return None


def wait_until(predicate, timeout: float, update=None):
    start = time.perf_counter()
    while time.perf_counter() - start < timeout:
        if predicate():
            return time.perf_counter() - start
        if update:
            update()
        time.sleep(0.02)
    return None


def is_alive(pid: int) -> bool:
    handle = kernel32.OpenProcess(SYNCHRONIZE, False, pid)
    if not handle:
        return False
    try:
        return kernel32.WaitForSingleObject(handle, 0) == 0x102  # WAIT_TIMEOUT
    finally:
        kernel32.CloseHandle(handle)


def close_app(pid: int, hwnd: int, timeout: float = 6.0):
    """先 WM_CLOSE 走正常退出；超时才只终止本测试启动的 pid。"""
    user32.PostMessageW(hwnd, WM_CLOSE, 0, 0)
    deadline = time.perf_counter() + timeout
    while time.perf_counter() < deadline:
        if not is_alive(pid):
            time.sleep(0.5)
            return
        time.sleep(0.05)
    handle = kernel32.OpenProcess(SYNCHRONIZE | PROCESS_TERMINATE, False, pid)
    if handle:
        kernel32.TerminateProcess(handle, 1)
        kernel32.WaitForSingleObject(handle, 3000)
        kernel32.CloseHandle(handle)
    time.sleep(0.5)


def _key_input(vk: int, up: bool = False) -> INPUT:
    inp = INPUT()
    inp.type = INPUT_KEYBOARD
    inp.ki = KEYBDINPUT(wVk=vk, wScan=0, dwFlags=KEYEVENTF_KEYUP if up else 0, time=0, dwExtraInfo=0)
    return inp


def send_combo(modifiers, vk: int, settle: float = 0.06):
    """用 SendInput 模拟真实键盘组合键。"""
    inputs = [_key_input(mod) for mod in modifiers] + [_key_input(vk), _key_input(vk, up=True)] + [_key_input(mod, up=True) for mod in reversed(modifiers)]
    arr = (INPUT * len(inputs))(*inputs)
    sent = user32.SendInput(len(inputs), arr, ctypes.sizeof(INPUT))
    if sent != len(inputs):
        raise RuntimeError(f'SendInput 失败：{sent}/{len(inputs)}，GetLastError={ctypes.get_last_error()}')
    time.sleep(settle)


class TargetWindow:
    """另一个进程的普通 Tk 窗口，用来制造“其它应用在前台”的状态。"""

    def __init__(self):
        self.root = tk.Tk()
        self.root.title('SummonHotkeyE2ETarget')
        self.root.geometry('360x140+120+120')
        self.root.configure(bg='#f3f4f6')
        self.root.attributes('-topmost', True)
        tk.Label(self.root, text='ApiMocktle summon hotkey E2E target', bg='#f3f4f6').pack(pady=40)
        self.root.update()
        self.hwnd = int(user32.GetAncestor(self.root.winfo_id(), 2))

    def update(self):
        self.root.update()

    def focus(self):
        user32.ShowWindow(self.hwnd, 9)  # SW_RESTORE
        user32.BringWindowToTop(self.hwnd)
        user32.SetForegroundWindow(self.hwnd)
        self.root.update()
        time.sleep(0.15)
        if int(user32.GetForegroundWindow() or 0) != self.hwnd:
            # 前台锁拒绝 SetForegroundWindow 时，向窗口中心发真实鼠标点击让它获得前台。
            rect = wt.RECT()
            user32.GetWindowRect(self.hwnd, ctypes.byref(rect))
            user32.SetCursorPos((rect.left + rect.right) // 2, (rect.top + rect.bottom) // 2)
            for flags in (0x0002, 0x0004):  # LEFTDOWN / LEFTUP
                mi = MOUSEINPUT(dx=0, dy=0, mouseData=0, dwFlags=flags, time=0, dwExtraInfo=0)
                inp = INPUT()
                inp.type = 0
                inp.mi = mi
                user32.SendInput(1, ctypes.byref(inp), ctypes.sizeof(INPUT))
            self.root.update()
            time.sleep(0.15)
        if int(user32.GetForegroundWindow() or 0) != self.hwnd:
            raise AssertionError('无法把测试目标窗口切到前台')
        print('  目标窗口已在前台')

    def close(self):
        try:
            self.root.destroy()
        except Exception:
            pass


def launch_app(exe_src: pathlib.Path, work: pathlib.Path):
    """复制到临时目录并启动，数据只写 <临时 exe>/data；返回 (proc, hwnd)。"""
    exe = work / 'apimocktle.exe'
    shutil.copy2(exe_src, exe)
    env = os.environ.copy()
    env.pop('WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS', None)
    with open(work / 'app.log', 'wb') as log:
        proc = subprocess.Popen(
            [str(exe)], cwd=str(work), env=env, stdout=log, stderr=subprocess.STDOUT,
            creationflags=subprocess.CREATE_NO_WINDOW,
        )
    deadline = time.perf_counter() + 30
    hwnd = None
    while time.perf_counter() < deadline:
        if proc.poll() is not None:
            raise RuntimeError(f'ApiMocktle 提前退出，exit={proc.returncode}；log={work / "app.log"}')
        hwnd = main_window(proc.pid)
        if hwnd:
            break
        time.sleep(0.2)
    if not hwnd:
        raise RuntimeError('30 秒内没有找到 ApiMocktle 主窗口')
    time.sleep(0.6)
    if not (work / 'data').is_dir():
        raise RuntimeError('没有在临时目录生成 data/：传入的 exe 不是带 portable feature 的构建')
    print(f'启动成功 pid={proc.pid} hwnd={hwnd}（隔离数据目录 {work / "data"}）')
    return proc, hwnd


def check_default_hotkey(proc, hwnd: int, target: TargetWindow):
    main = int(hwnd)

    print('[1] 其它应用前台 → Ctrl+O 呼出')
    target.focus()
    start = time.perf_counter()
    send_combo([VK_CONTROL], VK_O)
    wait = wait_until(lambda: int(user32.GetForegroundWindow() or 0) == main and not user32.IsIconic(main), 1.2, target.update)
    if wait is None:
        raise AssertionError('Ctrl+O 没有把 ApiMocktle 带到前台')
    total = time.perf_counter() - start
    if total > 1.0:
        raise AssertionError(f'呼出耗时 {total:.3f}s 超过 1 秒')
    print(f'  PASS：成为前台活动窗口，耗时 {total:.3f}s')

    print('[2] 前台再按 Ctrl+O → 最小化到任务栏；再按 → 恢复并聚焦')
    send_combo([VK_CONTROL], VK_O)
    if wait_until(lambda: bool(user32.IsIconic(main)), 1.0, target.update) is None:
        raise AssertionError('第二次 Ctrl+O 没有最小化主窗口')
    if not is_alive(proc.pid):
        raise AssertionError('最小化后进程不应退出')
    if not user32.IsWindowVisible(main):
        raise AssertionError('最小化后应保留任务栏窗口')
    sleep_deadline = time.perf_counter() + 0.35
    while time.perf_counter() < sleep_deadline:
        target.update()
        time.sleep(0.01)
    send_combo([VK_CONTROL], VK_O)
    if wait_until(lambda: (not user32.IsIconic(main)) and int(user32.GetForegroundWindow() or 0) == main, 1.2, target.update) is None:
        raise AssertionError('第三次 Ctrl+O 没有恢复并聚焦主窗口')
    print('  PASS：前台 → 最小化 → 恢复并聚焦，进程保持运行')


def check_exit_behavior(proc, hwnd: int, target: TargetWindow):
    print('[3] 正常关闭应用后，Ctrl+O 不启动、不残留窗口')
    close_app(proc.pid, hwnd)
    if is_alive(proc.pid):
        raise AssertionError('WM_CLOSE 后进程仍存活')
    target.focus()
    send_combo([VK_CONTROL], VK_O)
    time.sleep(0.8)
    if main_window(proc.pid) or is_alive(proc.pid):
        raise AssertionError('退出后按热键出现 ApiMocktle（不应启动应用）')
    stray = [item for item in enumerate_windows_titled_apimocktle()]
    if stray:
        raise AssertionError(f'退出后仍有 ApiMocktle 窗口：{stray}')
    print('  PASS：退出后热键无响应、无新窗口')


def enumerate_windows_titled_apimocktle():
    found = []

    def callback(hwnd, _lparam):
        title = window_title(hwnd)
        if user32.IsWindowVisible(hwnd) and title.startswith('ApiMocktle'):
            found.append((int(hwnd), title))
        return True

    user32.EnumWindows(EnumWindowsProc(callback), 0)
    return found


def write_config(work: pathlib.Path, shortcut: str):
    folder = work / 'data' / 'config'
    folder.mkdir(parents=True, exist_ok=True)
    (folder / 'app_config.json').write_text(json.dumps({'summon_hotkey': shortcut}), encoding='utf-8')


def check_saved_custom_hotkey(exe_src: pathlib.Path, work: pathlib.Path, target: TargetWindow):
    print('[4] 重启读取持久化的自定义绑定（Ctrl+Alt+M），旧 Ctrl+O 失效')
    write_config(work, 'control+alt+KeyM')
    proc, hwnd = launch_app(exe_src, work)
    try:
        target.focus()
        send_combo([VK_CONTROL], VK_O)
        time.sleep(0.4)
        target.update()
        if int(user32.GetForegroundWindow() or 0) != target.hwnd or user32.IsIconic(hwnd):
            raise AssertionError('自定义绑定生效后，旧 Ctrl+O 不应再影响 ApiMocktle')
        send_combo([VK_CONTROL, VK_MENU], VK_M)
        if wait_until(lambda: int(user32.GetForegroundWindow() or 0) == hwnd and not user32.IsIconic(hwnd), 1.2, target.update) is None:
            raise AssertionError('持久化的 Ctrl+Alt+M 没有把 ApiMocktle 带到前台')
        send_combo([VK_CONTROL, VK_MENU], VK_M)
        if wait_until(lambda: bool(user32.IsIconic(hwnd)), 1.0, target.update) is None:
            raise AssertionError('Ctrl+Alt+M 第二次没有最小化主窗口')
        print('  PASS：配置读回生效、旧键失效、新键可呼出与最小化')
    finally:
        close_app(proc.pid, hwnd)


def main():
    parser = argparse.ArgumentParser(description='ApiMocktle 全局呼出快捷键真实窗口验证')
    parser.add_argument('--exe', type=pathlib.Path, default=None, help='带 portable feature 的调试构建 exe（默认 src-tauri/target/debug/apimocktle.exe）')
    args = parser.parse_args()
    repo_root = pathlib.Path(__file__).resolve().parents[1]
    exe_src = (args.exe or (repo_root / 'src-tauri' / 'target' / 'debug' / 'apimocktle.exe')).resolve()
    if not exe_src.is_file():
        raise SystemExit(f'找不到 exe：{exe_src}；请先按脚本顶部说明构建 portable 调试版')

    work = pathlib.Path(tempfile.mkdtemp(prefix='apimocktle-summon-e2e-'))
    print(f'临时工作目录：{work}')
    target = TargetWindow()
    proc = None
    hwnd = None
    try:
        proc, hwnd = launch_app(exe_src, work)
        check_default_hotkey(proc, hwnd, target)
        check_exit_behavior(proc, hwnd, target)
        proc = None
        check_saved_custom_hotkey(exe_src, work, target)
        print('全部通过：默认热键切换、退出行为、自定义绑定持久化（真实窗口 + OS SendInput）。')
        return 0
    except Exception as exc:
        print(f'失败：{exc}')
        return 1
    finally:
        if proc is not None and proc.poll() is None:
            close_app(proc.pid, hwnd or main_window(proc.pid) or 0)
        target.close()
        shutil.rmtree(work, ignore_errors=True)


if __name__ == '__main__':
    sys.exit(main())
