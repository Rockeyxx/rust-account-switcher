package winutil

import (
	"errors"
	"log/slog"
)

func slogWin() *slog.Logger { return slog.New(slog.DiscardHandler) }

func emitStatus(string, map[string]string) {}

func startElevated(string, []string, StartOpts) error {
	return errors.New("RASwitcher never starts a launcher as administrator")
}

func stopWindowsService(string) error { return nil }
