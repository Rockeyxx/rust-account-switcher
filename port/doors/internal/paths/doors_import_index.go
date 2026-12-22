package paths

import (
	"path/filepath"

	"TcNo-Acc-Switcher/internal/portfiles"
)

func PortLoginCacheDir(root, platformKey string) (string, error) {
	ResetForTest(root)
	return LoginCacheDir(platformKey)
}

// PortAccountCacheDir gets the files of TcNo's folder.
//
//port:only-inputs
func PortAccountCacheDir(files map[string]string, platformKey, accountName string) (folder, problem string) {
	portfiles.In(files, []string{"."}, func(names []string) {
		root := filepath.Dir(names[0])
		ResetForTest(root)
		path, err := AccountCacheDir(platformKey, accountName)
		if err != nil {
			problem = err.Error()
			return
		}
		folder = portfiles.Inside(root, path)
	})
	return folder, problem
}
