package winutil

import (
	"os"
	"path/filepath"
)

//port:only-inputs
func PortReadLnkShortcut(data string) (target, arguments, icon string, err error) {
	folder, err := os.MkdirTemp("", "lnk-")
	if err != nil {
		return "", "", "", err
	}
	defer os.RemoveAll(folder)
	file := filepath.Join(folder, "launcher.lnk")
	if err := os.WriteFile(file, portBytes(data), 0o600); err != nil {
		return "", "", "", err
	}
	return ReadLnkShortcut(file)
}
