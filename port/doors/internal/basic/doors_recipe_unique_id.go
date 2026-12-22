package basic

import (
	"errors"
	"strings"
	"syscall"

	"TcNo-Acc-Switcher/internal/platform"
)

// PortReadUniqueID gets the files of the launcher.
//
//port:only-inputs
func PortReadUniqueID(key, recipe string, files []string, variables map[string]string, launcher string) (id, problem string) {
	folder := platform.NewPortFiles(files)
	defer folder.Remove()
	defer closeSharedLevelDBHandles("test")
	flow := portFlow(folder, key, recipe, variables, launcher)
	id, err := ReadUniqueID(key, flow.Descriptor, flow.Folder)
	problem = portIDProblem(folder, err)
	if strings.EqualFold(flow.Descriptor.UniqueIdMethod, "LEVELDB") && err != nil {
		problem = portLevelDBProblem(folder, err)
	}
	return folder.Out(id), problem
}

// portIDProblem has a fixed word for the errors of a library.
func portIDProblem(folder platform.PortFiles, err error) string {
	problem := portCause(folder, err)
	for _, start := range []string{"unique id regex compile", "read unique id: parse YAML file"} {
		if strings.HasPrefix(problem, start) {
			return start
		}
	}
	return problem
}

//port:only-inputs
func PortValidateDescriptorJSONUniqueID(id string) error { return validateDescriptorJSONUniqueID(id) }

func PortParseRockstarEmail(data string) string { return parseRockstarEmail([]byte(data)) }

// portLevelDBProblem names the step, because the other words are those of the library.
func portLevelDBProblem(folder platform.PortFiles, err error) string {
	if errors.As(err, new(syscall.Errno)) {
		return portCause(folder, err)
	}
	problem := folder.Out(err.Error())
	for _, own := range []string{"empty UniqueIdFile", "LEVELDB unique id requires", "bad leveldb reference"} {
		if strings.HasPrefix(problem, own) {
			return problem
		}
	}
	if strings.HasPrefix(problem, "read leveldb key") {
		return "read leveldb key"
	}
	return "open leveldb"
}

// PortReadDescriptorJSONFile has no inputs, because PortReadProtectedUniqueID and
// PortDescriptorJSONFile compare it.
//
//port:only-inputs
func PortReadDescriptorJSONFile(path string, protected bool) ([]byte, error) {
	return readDescriptorJSONFile(path, protected)
}

//port:only-inputs
func PortSelectDescriptorJSON(data, path string) (string, error) {
	return selectDescriptorJSON([]byte(data), path)
}
