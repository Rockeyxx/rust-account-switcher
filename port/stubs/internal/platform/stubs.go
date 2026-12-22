package platform

import (
	_ "embed"
	"os"

	"TcNo-Acc-Switcher/internal/settingsfile"
)

// The cut puts TcNo's Platforms.json next to this file.
//
//go:embed Platforms.json
var portPlatforms []byte

// PortFolder is a test folder. A door may set it.
var PortFolder = os.TempDir()

// PortSettings are the settings of the app. A door may set them.
var PortSettings = AppSettings{
	Version:           1,
	Language:          "en-US",
	PlatformExePaths:  map[string]string{},
	StatsEnabled:      true,
	AnimationsEnabled: true,
}

func LoadPlatformsJSON(string) ([]byte, error) { return portPlatforms, nil }

func ResolveExeDir() (string, error) { return PortFolder, nil }

// This one and the next do the same in TcNo, with a copy of the code.
func DefaultUserDataDir() (string, error) { return settingsfile.DefaultUserDataDir() }

func PortableUserDataDir(exeDir string) string { return settingsfile.PortableUserDataDir(exeDir) }

func LoadAppSettings(exeDir string) (AppSettings, error) { return loadSettings(exeDir) }

func loadSettings(string) (AppSettings, error) { return PortSettings, nil }

func saveSettingsAtomic(string, AppSettings) error { return nil }

func DefaultPlatformSettings() PlatformSettings {
	return PlatformSettings{
		TrayAccNumber:             3,
		ClosingMethod:             "Combined",
		AutoStart:                 true,
		ShowShortNotes:            true,
		ShowLastUsed:              true,
		AccountNotes:              map[string]string{},
		Shortcuts:                 []GameShortcutEntry{},
		AlwaysSwapOnShortcut:      true,
		ProfileImageExpiryDays:    7,
		PullAccountImagesOnSwitch: true,
	}
}

func LoadPlatformSettings(platformKey string) (PlatformSettings, error) {
	s := DefaultPlatformSettings()
	s.ClosingMethod, s.ClosingMethodForced = DescriptorClosingPolicy(platformKey)
	return s, nil
}

func InGamescopeSession() bool { return false }

func EmitActionBarStatus(string) {}

func EmitActionBarStatusI18n(string) {}

func EmitActionBarStatusI18nPlatform(string, string) {}

func EmitActionBarStatusI18nVars(string, map[string]string) {}

func TriggerDiscordPresenceRefresh() {}
