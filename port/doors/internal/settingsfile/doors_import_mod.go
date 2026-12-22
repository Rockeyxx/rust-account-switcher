package settingsfile

import (
	"os"
	"path/filepath"
	"strings"

	"TcNo-Acc-Switcher/internal/portfiles"
)

// {root} stands for the folder of the test, as in the package platform. That one cannot be used here,
// because it needs this package.
const portRoot = "{root}"

func portIn(files, variables map[string]string, call func(in, out func(string) string)) {
	portfiles.In(files, []string{"."}, func(paths []string) {
		root := filepath.Dir(paths[0])
		in := func(text string) string { return strings.ReplaceAll(text, portRoot, root) }
		// PortEnvironment in the package platform sets the same ones.
		_ = os.Setenv("APPDATA", in(variables["AppData"]))
		_ = os.Setenv("XDG_CONFIG_HOME", in(variables["XDG_CONFIG_HOME"]))
		_ = os.Setenv("HOME", in(variables["HOME"]))
		call(in, func(text string) string { return strings.ReplaceAll(text, root, portRoot) })
	})
}

//port:only-inputs
func PortDefaultUserDataDir(files, variables map[string]string) (folder string, found bool) {
	portIn(files, variables, func(_, out func(string) string) {
		path, err := DefaultUserDataDir()
		folder, found = out(path), err == nil
	})
	return folder, found
}

//port:only-inputs
func PortDefaultSearchDirs(files, variables map[string]string, exeDir string) (folders []string) {
	portIn(files, variables, func(in, out func(string) string) {
		for _, folder := range DefaultSearchDirs(in(exeDir)) {
			folders = append(folders, out(folder))
		}
	})
	return folders
}

//port:only-inputs
func PortDiscover(files, variables map[string]string, exeDir string) (file string, found bool) {
	portIn(files, variables, func(in, out func(string) string) {
		file, found = Discover(in(exeDir))
		file = out(file)
	})
	return file, found
}

//port:only-inputs
func PortFileInDir(files map[string]string, dir string) (file string, found bool) {
	portIn(files, nil, func(in, out func(string) string) {
		file, found = fileInDir(in(dir))
		file = out(file)
	})
	return file, found
}

//port:only-inputs
func PortIsDefaultUserDataDir(files, variables map[string]string, dir, exeDir string) (is bool) {
	portIn(files, variables, func(in, _ func(string) string) {
		is = IsDefaultUserDataDir(in(dir), in(exeDir))
	})
	return is
}
