package steam

import (
	"log/slog"
	"os"
	"path/filepath"

	"TcNo-Acc-Switcher/internal/actionlog"
	"TcNo-Acc-Switcher/internal/platform"
)

// PortSteamFolder is Steam's folder. A door may set it.
var PortSteamFolder = filepath.Join(os.TempDir(), "steam")

func LoadSettings() (Settings, error) {
	return Settings{
		PlatformSettings:     platform.DefaultPlatformSettings(),
		FolderPath:           PortSteamFolder,
		SteamShowVAC:         true,
		SteamShowLimited:     true,
		SteamShowLastLogin:   true,
		SteamShowAccUsername: true,
		SteamImageExpiryTime: 7,
		SteamOverrideState:   -1,
		CollectInfo:          true,
	}, nil
}

func steamLog() *slog.Logger { return slog.New(slog.DiscardHandler) }

func startsSteamAfterSwap(bool, bool) bool { return true }

func resolveAccountName(string) (string, bool) { return "", false }

func runningAsSwitchHelper() bool { return false }

func shouldHandOffSwitch(bool, bool) bool { return false }

func steamOfflineModeEnabled(Settings) bool { return false }

func steamDiagnosticIDs(string, string, string) []string { return nil }

func steamStaticAvatarID(string) string { return "" }

func tailSteamID(string) string { return "" }

func handOffSwitch(string, int) error { return nil }

func releaseSteamGuardRecord(string) error { return nil }

func removeFromOrder(string) error { return nil }

func setPersonaStateLocalConfig(string, string, int) error { return nil }

func RecordTrayRecentAfterSwap(string) {}

func (s *SteamService) StartSteamProfileRefresh() {}

func deleteMiniprofileCache(string) {}

func recordSteamSwitchState(*actionlog.SwitchAttempt, string, string, bool) {}
