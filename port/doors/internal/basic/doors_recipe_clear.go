package basic

import (
	"errors"
	"slices"

	"TcNo-Acc-Switcher/internal/platform"
)

// PortClearCurrentLogin returns all files afterwards.
//
//port:only-inputs
func PortClearCurrentLogin(key, recipe string, files []string, variables map[string]string, launcher string) (after []string, problem string) {
	folder := platform.NewPortFiles(files)
	defer folder.Remove()
	err := ClearCurrentLogin(FlowDeps{}, portFlow(folder, key, recipe, variables, launcher))
	return portFilesNow(folder), portCause(folder, err)
}

//port:only-inputs
func PortClearLoginForAddNew(key, recipe string, files []string, variables map[string]string, launcher string) (after []string, problem string) {
	folder := platform.NewPortFiles(files)
	defer folder.Remove()
	err := clearLoginForAddNew(FlowDeps{}, portFlow(folder, key, recipe, variables, launcher))
	return portFilesNow(folder), portCause(folder, err)
}

// PortResolveSwitchFilesToClear gets the texts in the registry by their place, and deletes the
// files that it finds.
//
//port:only-inputs
func PortResolveSwitchFilesToClear(key, recipe string, files []string, variables map[string]string, launcher string, values map[string]string) (found, after []string, problem string) {
	folder := platform.NewPortFiles(files)
	defer folder.Remove()
	readSwitchFileRegistryValue = func(place string) (any, uint32, error) {
		if text, known := values[place]; known {
			return folder.In(text), 1, nil
		}
		return nil, 0, errors.New("missing")
	}
	paths, err := resolveSwitchFilesToClear(portFlow(folder, key, recipe, variables, launcher))
	clearSwitchFiles(paths)
	for _, path := range paths {
		found = append(found, folder.Out(path))
	}
	slices.Sort(found)
	return found, portFilesNow(folder), portCause(folder, err)
}

// PortResolveRegistryDirSwitchFile has no inputs, because PortResolveSwitchFilesToClear compares it.
//
//port:only-inputs
func PortResolveRegistryDirSwitchFile(spec string) (string, error) {
	return resolveRegistryDirSwitchFile(spec)
}

func PortHasPathTraversal(raw string) bool { return hasPathTraversal(raw) }
