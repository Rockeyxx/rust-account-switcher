package steam

import (
	"path/filepath"
	"runtime"

	"TcNo-Acc-Switcher/internal/platform"
)

// portSteam makes the files and variables of a call. TcNo has a setting of its own for Steam's
// folder. RASwitcher has none, so it stays empty.
func portSteam(files []string, variables map[string]string, chosen string) platform.PortFiles {
	folder := platform.NewPortFiles(files)
	platform.PortEnvironment(folder.InAll(variables))
	PortSteamFolder = ""
	platform.PortSettings.PlatformExePaths = map[string]string{"Steam": folder.In(chosen)}
	return folder
}

// portFolderOf gives the call the same three things: files, variables and the program that the user chose.
func portFolderOf(files []string, variables map[string]string, chosen string, find func() (string, error)) (string, error) {
	folder := portSteam(files, variables, chosen)
	defer folder.Remove()
	found, err := find()
	return folder.Out(found), err
}

//port:only-inputs
func PortResolveInstallFolder(files []string, variables map[string]string, chosen string) (string, error) {
	return portFolderOf(files, variables, chosen, func() (string, error) {
		raw, err := platform.LoadPlatformsJSON("")
		if err != nil {
			return "", err
		}
		return ResolveInstallFolder("", Settings{}, platform.PortSettings, raw)
	})
}

//port:only-inputs
func PortInstallRoot(files []string, variables map[string]string, chosen string) (string, error) {
	return portFolderOf(files, variables, chosen, installRoot)
}

// PortAccountsRoot returns the folder whose accounts TcNo lists.
//
//port:only-inputs
func PortAccountsRoot(files []string, variables map[string]string, chosen string) (string, error) {
	return portFolderOf(files, variables, chosen, func() (string, error) {
		root, err := installRoot()
		return accountsRoot(root), err
	})
}

//port:only-inputs
func PortSteamRootCandidates(variables map[string]string, chosen string) []string {
	folder := portSteam(nil, variables, chosen)
	defer folder.Remove()
	var found []string
	for _, root := range steamRootCandidates() {
		found = append(found, folder.Out(root))
	}
	return found
}

//port:only-inputs
func PortSteamExePath(files []string, variables map[string]string, root string) string {
	folder := portSteam(files, variables, "")
	defer folder.Remove()
	return folder.Out(SteamExePath(folder.In(root)))
}

//port:only-inputs
func PortSteamExeFromCatalog(files []string, variables map[string]string) string {
	folder := portSteam(files, variables, "")
	defer folder.Remove()
	return folder.Out(steamExeFromCatalog())
}

//port:only-inputs
func PortSteamExeBaseName(variables map[string]string) string {
	platform.PortEnvironment(variables)
	return steamExeBaseName()
}

//port:only-inputs
func PortFileExists(files []string, path string) bool {
	folder := portSteam(files, nil, "")
	defer folder.Remove()
	return fileExists(folder.In(path))
}

// PortDefaultFolderPath leaves out the separator at the end.
//
//port:only-inputs
func PortDefaultFolderPath(variables map[string]string) string {
	platform.PortEnvironment(variables)
	if folder := defaultFolderPath(); folder != "" {
		return filepath.Clean(folder)
	}
	return ""
}

// PortDefaultFolderPathFor and the next one have no inputs. The first one is a part of
// PortDefaultFolderPath, and TcNo needs the second one only if it cannot read Platforms.json.
//
//port:only-inputs
func PortDefaultFolderPathFor() string { return defaultFolderPathFor(runtime.GOOS) }

//port:only-inputs
func PortDefaultSteamExeNameFor() string { return defaultSteamExeNameFor(runtime.GOOS) }
