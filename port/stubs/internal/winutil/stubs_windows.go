package winutil

import "golang.org/x/sys/windows"

func attachForegroundAndTarget(windows.HWND, windows.HWND, uint32) attachThreadGuard {
	return attachThreadGuard{}
}

func (g *attachThreadGuard) detach() {}
