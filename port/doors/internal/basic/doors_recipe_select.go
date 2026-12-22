package basic

import (
	"bytes"
	"encoding/json"
	"strings"

	"TcNo-Acc-Switcher/internal/platform"

	"github.com/tidwall/gjson"
	"github.com/tidwall/sjson"
)

//port:only-inputs
func PortExpandPlatformPath(variables map[string]string, s, folder, uniqueID, fileName, largest string) string {
	platform.PortEnvironment(variables)
	return expandPlatformPath(s, folder, platform.PathTokenContext{
		PlatformFolder: "not this one", UniqueID: uniqueID, FileName: fileName, LargestPath: largest,
	})
}

func PortJwtPayload(token string) string { return string(jwtPayload(token)) }

//port:only-inputs
func PortJwtClaimString(payload, path string) string { return jwtClaimString([]byte(payload), path) }

func PortParseYAMLSelect(raw string) (file, path, transforms string, err error) {
	q, err := parseYAMLSelect(raw)
	return q.filePath, q.jsonPath, q.transforms, err
}

// PortReadYAMLAsJSON gets the text of the file. The words of the YAML library are not TcNo's.
//
//port:only-inputs
func PortReadYAMLAsJSON(text string) (result, problem string) {
	folder := platform.NewPortFiles([]string{"a.yaml=" + text})
	defer folder.Remove()
	data, err := readYAMLAsJSON(folder.In(platform.PortRoot + "/a.yaml"))
	if err != nil {
		return "", portProblem(err)
	}
	// Without Go's escapes for HTML.
	var out bytes.Buffer
	var value any
	decoder := json.NewDecoder(bytes.NewReader(data))
	decoder.UseNumber()
	if err := decoder.Decode(&value); err != nil {
		panic(err)
	}
	encoder := json.NewEncoder(&out)
	encoder.SetEscapeHTML(false)
	if err := encoder.Encode(value); err != nil {
		panic(err)
	}
	return strings.TrimSpace(out.String()), ""
}

func PortParseDescriptorJSONQuery(raw string) (file, path, delimiter string, first, last bool, err error) {
	q, err := parseDescriptorJSONQuery(raw)
	return q.filePath, q.jsonPath, q.delimiter, q.first, q.last, err
}

//port:only-inputs
func PortSelectValue(reference, data string) (string, error) {
	q, err := parseDescriptorJSONQuery(reference)
	if err != nil {
		return "", err
	}
	return q.selectValue([]byte(data))
}

// PortGJSON is the library's own answer. TcNo's callers depend on it.
//
//port:only-inputs
func PortGJSON(data, path string) (text string, exists bool) {
	result := gjson.Get(data, path)
	return result.String(), result.Exists()
}

// PortSJSON is what TcNo's callers write: flow.go sets the text of a value with SetRawBytes.
//
//port:only-inputs
func PortSJSON(data, path, raw string) string {
	changed, err := sjson.SetRaw(data, path, raw)
	if err != nil {
		panic(err)
	}
	return changed
}

// PortDescriptorJSONFile says how reading a file ends.
//
//port:only-inputs
func PortDescriptorJSONFile(files []string, name string) (text, problem string) {
	folder := platform.NewPortFiles(files)
	defer folder.Remove()
	data, err := readDescriptorJSONFile(folder.In(name), false)
	if err != nil {
		return "", portProblem(err)
	}
	return string(data), ""
}

// PortSelectYAMLValue gets a reference whose file is in the test folder.
//
//port:only-inputs
func PortSelectYAMLValue(files []string, reference string) (value, problem string) {
	folder := platform.NewPortFiles(files)
	defer folder.Remove()
	q, err := parseYAMLSelect(reference)
	if err != nil {
		return "", portProblem(err)
	}
	value, err = selectYAMLValue(q, folder.In(q.filePath))
	return value, portProblem(err)
}

// PortResolveYAMLSelectFile has no file that fits. PortSelectYAMLValue has some.
func PortResolveYAMLSelectFile(pattern string) (file, problem string) {
	file, err := resolveYAMLSelectFile(pattern)
	return file, portProblem(err)
}

// portProblem takes away paths and the words of the system and of the libraries.
func portProblem(err error) string {
	if err == nil {
		return ""
	}
	problem, _, _ := strings.Cut(err.Error(), ":")
	problem, _, _ = strings.Cut(problem, ` "`)
	if problem == "glob" {
		return "not a valid pattern"
	}
	return problem
}
