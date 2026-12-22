package basic

import (
	"errors"
	"path/filepath"
	"strings"

	"TcNo-Acc-Switcher/internal/paths"
	"TcNo-Acc-Switcher/internal/platform"
	"TcNo-Acc-Switcher/internal/portfiles"
)

// PortMigrateLegacyRiotAccount gets the files of TcNo's folder. It returns the new ID, the problem and
// the files of the account "Nova" afterwards.
//
//port:only-inputs
func PortMigrateLegacyRiotAccount(files []string, uniqueIDFile, oldID string) (newID, problem string, after map[string]string) {
	folder := platform.NewPortFiles(files)
	defer folder.Remove()
	root := folder.In(platform.PortRoot)
	paths.ResetForTest(root)
	before := PortLoginFolder
	PortLoginFolder = filepath.Join(root, "LoginCache")
	defer func() { PortLoginFolder = before }()

	newID, err := migrateLegacyRiotAccount(platform.Descriptor{UniqueIdFile: uniqueIDFile}, "Riot Games", oldID, "Nova")
	switch {
	case errors.Is(err, errNotLegacyLayout):
		problem = "current"
	case err != nil:
		// What follows is the text of the YAML reader.
		problem, _, _ = strings.Cut(err.Error(), ": ")
	}
	saved := filepath.Join(PortLoginFolder, "Riot Games", "Nova")
	if isDir(saved) {
		after = portfiles.Read(saved)
	}
	return newID, problem, after
}

//port:only-inputs
func PortIsDir(files []string, path string) bool {
	folder := platform.NewPortFiles(files)
	defer folder.Remove()
	return isDir(folder.In(path))
}
