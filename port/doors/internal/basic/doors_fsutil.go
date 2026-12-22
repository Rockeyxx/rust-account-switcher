package basic

import (
	"path/filepath"
	"strings"
	"syscall"

	"TcNo-Acc-Switcher/internal/portfiles"
)

//port:only-inputs
func PortCopyFile(files map[string]string, src, dst string) (after map[string]string, cause string) {
	after = portfiles.In(files, []string{src, dst}, func(paths []string) {
		cause = portfiles.Cause(copyFile(paths[0], paths[1]))
	})
	return after, cause
}

//port:only-inputs
func PortCopyFileToDir(files map[string]string, src, dir string) (after map[string]string, cause string) {
	after = portfiles.In(files, []string{src, dir}, func(paths []string) {
		cause = portfiles.Cause(copyFileToDir(paths[0], paths[1]))
	})
	return after, cause
}

//port:only-inputs
func PortCopyDir(files map[string]string, src, dst string) (after map[string]string, cause string) {
	after = portfiles.In(files, []string{src, dst}, func(paths []string) {
		cause = portfiles.Cause(copyDir(paths[0], paths[1]))
	})
	return after, cause
}

// PortIsSharingViolationErr gets the number of an error, because TcNo looks for words in its text.
//
//port:only-inputs
func PortIsSharingViolationErr(number uint32) bool {
	return isSharingViolationErr(syscall.Errno(number))
}

// PortGlob is Go's own function. TcNo's callers depend on what it finds.
//
//port:only-inputs
func PortGlob(files map[string]string, pattern string) (found []string, valid bool) {
	found = []string{}
	portfiles.In(files, []string{pattern}, func(paths []string) {
		root := strings.TrimSuffix(paths[0], string(filepath.Separator)+filepath.FromSlash(pattern))
		matches, err := filepath.Glob(paths[0])
		valid = err == nil
		for _, match := range matches {
			found = append(found, portfiles.Inside(root, match))
		}
	})
	return found, valid
}
