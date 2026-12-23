package basic

import (
	"path/filepath"

	"TcNo-Acc-Switcher/internal/platform"
)

// PortLogin restores the login in `LoginCache/<key>/Player`, and returns all files afterwards.
//
//port:only-inputs
func PortLogin(key, recipe string, files []string, variables map[string]string, launcher string) (after []string, problem string) {
	folder := platform.NewPortFiles(files)
	defer folder.Remove()
	return portLogin(folder, portFlow(folder, key, recipe, variables, launcher))
}

func portLogin(folder platform.PortFiles, flow FlowContext) (after []string, problem string) {
	root := folder.In(platform.PortRoot)
	PortLoginFolder = filepath.Join(root, "LoginCache")
	err := Login(FlowDeps{}, flow, "Player")
	return portFilesNow(folder), portCause(folder, err)
}

//port:only-inputs
func PortReadRegistryDump(files []string) (dump, problem string) {
	folder := platform.NewPortFiles(files)
	defer folder.Remove()
	entries, err := readRegistryDump(folder.In(platform.PortRoot))
	if err != nil {
		return "", "invalid"
	}
	if entries == nil {
		return "{}", ""
	}
	return portJSON(entries), ""
}
