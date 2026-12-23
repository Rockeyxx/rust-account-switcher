package basic

import (
	"bytes"
	"strconv"
	"strings"

	"TcNo-Acc-Switcher/internal/platform"
)

// PortCredentialSession returns what the recipe says about the login.
//
//port:only-inputs
func PortCredentialSession(key, recipe string, files []string, variables map[string]string, launcher string) (found []string, problem string) {
	folder := platform.NewPortFiles(files)
	defer folder.Remove()
	cfg, err := credentialSessionConfiguration(portFlow(folder, key, recipe, variables, launcher))
	if err != nil {
		return nil, portCause(folder, err)
	}
	return []string{portName(folder)(cfg.directory), cfg.idFile, cfg.idPath, cfg.fallbackFile, cfg.fallbackPath}, ""
}

// PortCheckSessionFiles gets the files by their names. The content `size:9` stands for 9 bytes.
//
//port:only-inputs
func PortCheckSessionFiles(files map[string]string) string {
	real := map[string][]byte{}
	for name, content := range files {
		data := []byte(content)
		if size, isSize := strings.CutPrefix(content, "size:"); isSize {
			length, err := strconv.Atoi(size)
			port(err)
			data = bytes.Repeat([]byte("x"), length)
		}
		real[name] = data
	}
	return portCause(platform.PortFiles{}, validateCredentialSessionFiles(credentialSessionConfig{}, real, false))
}

// PortReadCredentialSessionFile has no inputs, because PortSaveSession and PortRestoreSession compare it.
//
//port:only-inputs
func PortReadCredentialSessionFile(path string, limit int64) ([]byte, error) {
	return readCredentialSessionFile(path, limit)
}
