package steam

import (
	"errors"
	"time"
)

// PortRelaunchIfSteamVanishes gets what each look at the running programs finds. After the last one,
// Steam runs. It returns whether Steam was started again, how often, and after how many looks the
// watch has ended.
//
//port:only-inputs
func PortRelaunchIfSteamVanishes(found []bool, fails bool, watchMs, pollMs int) (again bool, starts, looks int, failed bool) {
	if pollMs <= 0 || watchMs/pollMs > 1000 {
		return // TcNo's loop would not end.
	}
	running := func() bool {
		looks++
		return looks > len(found) || found[looks-1]
	}
	relaunch := func() error {
		starts++
		if fails {
			return errors.New("made-up error")
		}
		return nil
	}
	again, err := relaunchIfSteamVanishes(running, relaunch, func(time.Duration) {},
		time.Duration(watchMs)*time.Millisecond, time.Duration(pollMs)*time.Millisecond)
	return again, starts, looks, err != nil
}

// The number goes up with each call, so it cannot be recorded.
//
//port:only-inputs
func PortBeginSteamLaunchWatch() uint64 { return 0 }

// It looks at the programs of this PC.
//
//port:only-inputs
func PortSteamIsRunning() bool { return false }

// PortInstallRoot in doors_steam_root.go compares the same search with made-up folders.
//
//port:only-inputs
func PortResolveSteamRootQuiet() string { return "" }
