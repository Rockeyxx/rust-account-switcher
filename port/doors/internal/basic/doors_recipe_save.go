package basic

import (
	"os"
	"path/filepath"
	"regexp"
	"strings"

	"TcNo-Acc-Switcher/internal/paths"
	"TcNo-Acc-Switcher/internal/platform"

	"github.com/tidwall/gjson"
)

const portAccount = "Player"

var portNewID = regexp.MustCompile(`^[0-9a-f]{16}$`)

// PortSaveCurrentAfterKill returns the files of the saved login. `{new id}` stands for an ID that
// was made for it.
//
//port:only-inputs
func PortSaveCurrentAfterKill(key, recipe string, files []string, variables map[string]string, launcher string) (saved []string, problem string) {
	folder := platform.NewPortFiles(files)
	defer folder.Remove()
	return portSave(folder, portFlow(folder, key, recipe, variables, launcher))
}

func portSave(folder platform.PortFiles, flow FlowContext) (saved []string, problem string) {
	defer closeSharedLevelDBHandles("test")
	PortLoginFolder = filepath.Join(folder.In(platform.PortRoot), "LoginCache")
	paths.ResetForTest(folder.In(platform.PortRoot + "/Data"))
	if err := saveCurrentAfterKill(FlowDeps{}, portAccount, flow); err != nil {
		return nil, portIDProblem(folder, err)
	}
	for _, file := range portAllFiles(filepath.Join(PortLoginFolder, flow.PlatformKey, portAccount), portName(folder)) {
		name, content, isFile := strings.Cut(file, "=")
		if isFile && portNewID.MatchString(content) {
			file = name + "={new id}"
		}
		saved = append(saved, file)
	}
	return saved, ""
}

// PortValidateLiveLoginFiles gets the files that a login needs.
//
//port:only-inputs
func PortValidateLiveLoginFiles(files, required []string) string {
	folder := platform.NewPortFiles(files)
	defer folder.Remove()
	platform.PortEnvironment(nil)
	var places []string
	for _, path := range required {
		places = append(places, folder.In(path))
	}
	return portCause(folder, validateLiveLoginFiles(platform.Descriptor{RequiredLoginFiles: places}, platform.PathTokenContext{}))
}

// PortValidateSavedLoginFiles gets the folder with the saved login.
//
//port:only-inputs
func PortValidateSavedLoginFiles(key, recipe string, files []string, variables map[string]string, launcher, saved string) string {
	folder := platform.NewPortFiles(files)
	defer folder.Remove()
	flow := portFlow(folder, key, recipe, variables, launcher)
	return portCause(folder, validateSavedLoginFiles(flow, folder.In(saved)))
}

//port:only-inputs
func PortSelectJSONLoginValue(data, path string, first, last bool, delimiter string) string {
	return selectJSONLoginValue(gjson.Get(data, path), first, last, delimiter)
}

// PortEnsureUniqueIDOnSave returns the content of the ID file afterwards too.
//
//port:only-inputs
func PortEnsureUniqueIDOnSave(files []string, file string) (id, content, problem string) {
	folder := platform.NewPortFiles(files)
	defer folder.Remove()
	platform.PortEnvironment(nil)
	descriptor := platform.Descriptor{UniqueIdMethod: "CREATE_ID_FILE", UniqueIdFile: folder.In(file)}
	id, err := ensureUniqueIDOnSave("Example", descriptor, platform.PathTokenContext{})
	data, _ := os.ReadFile(folder.In(file))
	content = string(data)
	if portNewID.MatchString(id) && content == id {
		id, content = "{new id}", "{new id}"
	}
	return id, content, portCause(folder, err)
}

// PortUniqueIDForAccountName is not ported and has no inputs. The app's own accounts.json has the
// ID of each account.
//
//port:only-inputs
func PortUniqueIDForAccountName(key, name string) string { return uniqueIDForAccountName(key, name) }
