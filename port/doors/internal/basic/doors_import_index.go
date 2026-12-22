package basic

import (
	"errors"
	"path/filepath"
	"strings"

	"TcNo-Acc-Switcher/internal/paths"
	"TcNo-Acc-Switcher/internal/portfiles"
)

type PortAccountList struct {
	IDs      map[string]string
	LastUsed map[string]string
}

// The files are TcNo's folder.
func portData(files map[string]string, call func()) {
	portfiles.In(files, []string{"."}, func(names []string) {
		paths.ResetForTest(filepath.Dir(names[0]))
		call()
	})
}

// TcNo puts the path in front of the errors of the list. Those of the JSON reader become one word.
func portListError(err error) string {
	switch inner := errors.Unwrap(err); {
	case err == nil:
		return ""
	case strings.HasPrefix(err.Error(), "decode "):
		return "invalid"
	case inner != nil && strings.HasPrefix(inner.Error(), "account index"), inner != nil && strings.HasPrefix(inner.Error(), "unrecognized"):
		return inner.Error()
	}
	return portfiles.Cause(err)
}

//port:only-inputs
func PortReadIdsFile(files map[string]string, platformKey string) (list PortAccountList, problem string) {
	portData(files, func() {
		file, err := readIdsFile(platformKey)
		list, problem = PortAccountList{file.IDs, file.LastUsed}, portListError(err)
	})
	return list, problem
}

//port:only-inputs
func PortReadIDs(files map[string]string, platformKey string) (ids map[string]string, problem string) {
	portData(files, func() {
		var err error
		ids, err = readIDs(platformKey)
		problem = portListError(err)
	})
	return ids, problem
}

//port:only-inputs
func PortReadOrder(files map[string]string, platformKey string) (order []string, problem string) {
	portData(files, func() {
		var err error
		order, err = readOrder(platformKey)
		order = append([]string{}, order...) // without a file it is nil, which means the same
		problem = portfiles.Cause(err)
	})
	return order, problem
}

func PortLoginCacheRoot(root, platformKey string) (string, error) {
	paths.ResetForTest(root)
	return loginCacheRoot(platformKey)
}

func PortIdsPath(root, platformKey string) (string, error) {
	paths.ResetForTest(root)
	return idsPath(platformKey)
}

func PortOrderPath(root, platformKey string) (string, error) {
	paths.ResetForTest(root)
	return orderPath(platformKey)
}
