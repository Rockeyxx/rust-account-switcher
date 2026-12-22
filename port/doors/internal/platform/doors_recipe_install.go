package platform

import (
	"path/filepath"
	"slices"

	winos "TcNo-Acc-Switcher/internal/platform/os/windows"
)

// PortShortcuts returns the shortcuts with this name.
//
//port:only-inputs
func PortShortcuts(files []string, variables map[string]string, title string) (found []string) {
	folder := NewPortFiles(files)
	defer folder.Remove()
	PortEnvironment(folder.InAll(variables))
	for _, path := range winos.OrderedLnkPathsForTitle(title) {
		found = append(found, filepath.ToSlash(folder.Out(path)))
	}
	return found
}

// PortShownLaunchers returns the launchers that TcNo shows after a start. The files are the
// programs. `known` is empty at the first start.
//
//port:only-inputs
func PortShownLaunchers(files []string, variables map[string]string, names, known, shown []string) (now []string) {
	folder := NewPortFiles(files)
	defer folder.Remove()
	PortEnvironment(folder.InAll(variables))
	settings := &AppSettings{KnownPlatforms: known}
	for _, name := range known {
		if !slices.Contains(shown, name) {
			settings.DisabledPlatforms = append(settings.DisabledPlatforms, name)
		}
	}
	service := &PlatformService{}
	if len(known) == 0 {
		service.seedDisabledPlatformsForFirstLaunch(settings, portPlatforms, names)
	} else {
		service.adoptNewPlatforms(settings, portPlatforms, names)
	}
	for _, name := range names {
		if !slices.Contains(settings.DisabledPlatforms, name) {
			now = append(now, name)
		}
	}
	return now
}
