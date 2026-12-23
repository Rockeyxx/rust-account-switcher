package basic

import (
	"encoding/json"
	"strings"

	"TcNo-Acc-Switcher/internal/platform"

	"go.yaml.in/yaml/v3"
)

// PortPatchConfigValue returns the new file as JSON, because TcNo writes a YAML file in its own way.
// Nothing if the file stays as it is because of an error.
//
//port:only-inputs
func PortPatchConfigValue(data, format, path, value string) string {
	patched, _, err := patchConfigValue([]byte(data), format, path, value)
	if err != nil {
		return ""
	}
	return portAsJSON(string(patched))
}

// PortApplyConfigOverrides returns all files afterwards, and YAML files as JSON.
//
//port:only-inputs
func PortApplyConfigOverrides(key, recipe string, files []string, variables map[string]string, launcher string) (after []string, problem string) {
	folder := platform.NewPortFiles(files)
	defer folder.Remove()
	err := applyConfigOverrides(portFlow(folder, key, recipe, variables, launcher))
	for _, file := range portFilesNow(folder) {
		if name, content, _ := strings.Cut(file, "="); strings.HasSuffix(name, ".yaml") {
			file = name + "=" + portAsJSON(content)
		}
		after = append(after, file)
	}
	return after, portCause(folder, err)
}

func portAsJSON(text string) string {
	var value any
	port(yaml.Unmarshal([]byte(text), &value))
	data, err := json.Marshal(value)
	port(err)
	return string(data)
}
