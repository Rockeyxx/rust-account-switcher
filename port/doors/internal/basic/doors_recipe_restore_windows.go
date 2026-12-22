package basic

import "TcNo-Acc-Switcher/internal/platform"

// PortLoginRegistry also gets the values of the registry as portRegistry takes them, and returns
// them afterwards.
//
//port:only-inputs
func PortLoginRegistry(key, recipe string, files []string, variables map[string]string, launcher string, values []string) (after, registry []string, problem string) {
	folder := platform.NewPortFiles(files)
	defer folder.Remove()
	portRegistry(values)
	defer portClearRegistry()
	after, problem = portLogin(folder, portFlow(folder, key, recipe, variables, launcher))
	return after, portRegistryNow(), problem
}
