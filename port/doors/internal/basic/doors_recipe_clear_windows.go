package basic

import "TcNo-Acc-Switcher/internal/platform"

// PortClearRegistry also gets the values of the registry as portRegistry takes them, and returns
// them afterwards.
//
//port:only-inputs
func PortClearRegistry(key, recipe string, files []string, variables map[string]string, launcher string, values []string) (after, registry []string, problem string) {
	folder := platform.NewPortFiles(files)
	defer folder.Remove()
	portRegistry(values)
	defer portClearRegistry()
	err := ClearCurrentLogin(FlowDeps{}, portFlow(folder, key, recipe, variables, launcher))
	return portFilesNow(folder), portRegistryNow(), portCause(folder, err)
}
