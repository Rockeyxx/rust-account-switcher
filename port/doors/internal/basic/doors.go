package basic

import (
	"encoding/json"
	"errors"
	"path/filepath"
	"strings"
	"syscall"

	"TcNo-Acc-Switcher/internal/platform"
	"TcNo-Acc-Switcher/internal/portfiles"
)

// portFlow is a launcher in a test folder. `Installation` in
// crates/core/tests/port_cases/installation.rs makes the same one. The recipe is written as in
// Platforms.json, with `{root}` for the test folder.
func portFlow(folder platform.PortFiles, key, recipe string, variables map[string]string, launcher string) FlowContext {
	platform.PortEnvironment(folder.InAll(variables))
	quoted, err := json.Marshal(key)
	port(err)
	// A path of Windows has to be escaped in JSON.
	root, err := json.Marshal(folder.In(platform.PortRoot))
	port(err)
	inside := string(root[1 : len(root)-1])
	raw := `{"Platforms":{` + string(quoted) + `:` + strings.ReplaceAll(recipe, platform.PortRoot, inside) + `}}`
	descriptor, err := platform.ParseDescriptor([]byte(raw), key)
	port(err)
	launcher = folder.In(launcher)
	return FlowContext{
		PlatformKey: key,
		Descriptor:  descriptor,
		Folder:      launcher,
		PathCtx:     platform.PathTokenContext{PlatformFolder: launcher},
	}
}

// portCause is the text of an error of TcNo, or what an error of the system means.
func portCause(folder platform.PortFiles, err error) string {
	if err == nil {
		return ""
	}
	if number := syscall.Errno(0); errors.As(err, &number) {
		return portfiles.Cause(err)
	}
	if folder == (platform.PortFiles{}) {
		return err.Error()
	}
	return folder.Out(err.Error())
}

// portFilesNow returns all files of the test folder with their contents, and the folders.
func portFilesNow(folder platform.PortFiles) []string {
	return portAllFiles(folder.In(platform.PortRoot), portName(folder))
}

// portName makes the name of a file the same on both systems.
func portName(folder platform.PortFiles) func(string) string {
	return func(name string) string { return filepath.ToSlash(folder.Out(name)) }
}
