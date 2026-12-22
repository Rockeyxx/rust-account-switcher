package basic

import (
	"os"
	"path/filepath"
	"strings"

	"TcNo-Acc-Switcher/internal/platform"
	"TcNo-Acc-Switcher/internal/winutil"
)

// PortUniqueFromRegKey gets the values of the registry as portRegistry takes them.
//
//port:only-inputs
func PortUniqueFromRegKey(values []string, place string) (id, problem string) {
	portRegistry(values)
	defer portClearRegistry()
	id, err := uniqueFromRegKey(platform.Descriptor{UniqueIdFile: place})
	return id, portCause(platform.PortFiles{}, err)
}

// PortReadProtectedUniqueID first encrypts all files whose name ends with `.dpapi`.
//
//port:only-inputs
func PortReadProtectedUniqueID(key, recipe string, files []string, variables map[string]string, launcher string) (id, problem string) {
	folder := platform.NewPortFiles(files)
	defer folder.Remove()
	portProtect(folder)
	flow := portFlow(folder, key, recipe, variables, launcher)
	id, err := ReadUniqueID(key, flow.Descriptor, flow.Folder)
	problem = portCause(folder, err)
	if strings.HasPrefix(problem, "decrypt descriptor JSON file") || problem == "Other" {
		problem = "cannot be decrypted"
	}
	return id, problem
}

func portProtect(folder platform.PortFiles) {
	port(filepath.WalkDir(folder.In(platform.PortRoot), func(path string, entry os.DirEntry, err error) error {
		if err != nil || entry.IsDir() || !strings.HasSuffix(path, ".dpapi") {
			return err
		}
		plain, err := os.ReadFile(path)
		port(err)
		data, err := winutil.DPAPIProtect(plain)
		port(err)
		return os.WriteFile(path, data, 0o600)
	}))
}
