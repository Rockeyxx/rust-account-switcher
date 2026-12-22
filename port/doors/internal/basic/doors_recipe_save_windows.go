package basic

import "TcNo-Acc-Switcher/internal/platform"

// PortSaveRegistry also gets the values of the registry as portRegistry takes them.
//
//port:only-inputs
func PortSaveRegistry(key, recipe string, files []string, variables map[string]string, launcher string, values []string) (saved []string, problem string) {
	folder := platform.NewPortFiles(files)
	defer folder.Remove()
	portRegistry(values)
	defer portClearRegistry()
	return portSave(folder, portFlow(folder, key, recipe, variables, launcher))
}
