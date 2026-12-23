package basic

import (
	"encoding/base64"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"strconv"
	"strings"

	"TcNo-Acc-Switcher/internal/platform"
	"TcNo-Acc-Switcher/internal/winutil"
)

const portTarget = "credentials.com.epicgames.eglv2.prod"

var portHolder = regexp.MustCompile(`\.tcno-session-reset-\d+`)

// PortSaveSession gets the credentials as portCredentials takes them, and encrypts all files whose
// name ends with `.dpapi`. It returns the parts of the saved login.
//
//port:only-inputs
func PortSaveSession(key, recipe string, files []string, variables map[string]string, launcher string, credentials []string, id string) (saved []string, problem string) {
	folder, flow, remove := portSession(key, recipe, files, variables, launcher, credentials)
	defer remove()
	login := folder.In(platform.PortRoot + "/LoginCache")
	if err := saveCredentialSessionSnapshot(login, id, flow); err != nil {
		return nil, portSessionProblem(folder, err)
	}
	protected, err := os.ReadFile(filepath.Join(login, flow.Descriptor.Extras.CredentialSession.SnapshotFile))
	port(err)
	plain, err := winutil.DPAPIUnprotect(protected)
	port(err)
	snapshot := credentialSessionSnapshot{}
	port(json.Unmarshal(plain, &snapshot))
	saved = []string{fmt.Sprintf("version=%d", snapshot.Version), "id=" + snapshot.UniqueID}
	if !snapshot.Credential.empty() {
		saved = append(saved, "credential="+portCredential(snapshot.Credential.native()))
	}
	for name, data := range snapshot.AuthFiles {
		saved = append(saved, "file "+name+"="+portPlain(name, string(data)))
	}
	slices.Sort(saved)
	return saved, ""
}

// PortRestoreSession gets the JSON of a saved login. The files in it are encrypted as in
// PortSaveSession. It returns all files and credentials afterwards.
//
//port:only-inputs
func PortRestoreSession(key, recipe string, files []string, variables map[string]string, launcher string, credentials []string, saved, id string) (after, left []string, problem string) {
	folder, flow, remove := portSession(key, recipe, files, variables, launcher, credentials)
	defer remove()
	PortLoginFolder = filepath.Join(folder.In(platform.PortRoot), "LoginCache")
	if saved != "" {
		file := filepath.Join(PortLoginFolder, key, portAccount, flow.Descriptor.Extras.CredentialSession.SnapshotFile)
		port(os.MkdirAll(filepath.Dir(file), 0o700))
		data, err := winutil.DPAPIProtect([]byte(portProtectInside(saved)))
		port(err)
		port(os.WriteFile(file, data, 0o600))
	}
	apply, done, err := prepareCredentialSessionRestore(flow, portAccount, id)
	if err == nil {
		err = apply()
		done()
	}
	port(os.RemoveAll(PortLoginFolder))
	after, left = portSessionNow(folder)
	return after, left, portSessionProblem(folder, err)
}

//port:only-inputs
func PortClearSession(key, recipe string, files []string, variables map[string]string, launcher string, credentials []string) (after, left []string, problem string) {
	folder, flow, remove := portSession(key, recipe, files, variables, launcher, credentials)
	defer remove()
	err := clearCredentialSession(flow)
	after, left = portSessionNow(folder)
	return after, left, portSessionProblem(folder, err)
}

func portSession(key, recipe string, files []string, variables map[string]string, launcher string, credentials []string) (folder platform.PortFiles, flow FlowContext, remove func()) {
	folder = platform.NewPortFiles(files)
	portProtect(folder)
	portForget()
	for _, text := range credentials {
		parts := strings.SplitN(text, "|", 6)
		persist, err := strconv.ParseUint(parts[4], 10, 32)
		port(err)
		port(winutil.WriteCredential(winutil.Credential{TargetName: parts[0], UserName: parts[1], TargetAlias: parts[2], Comment: parts[3], Persist: uint32(persist), Blob: []byte(parts[5])}))
	}
	return folder, portFlow(folder, key, recipe, variables, launcher), func() {
		portForget()
		folder.Remove()
	}
}

func portForget() {
	if err := winutil.DeleteCredential(portTarget); !errors.Is(err, winutil.ErrCredentialNotFound) {
		port(err)
	}
}

// portCredential is `target|user|alias|comment|persist|secret`.
func portCredential(credential winutil.Credential) string {
	return strings.Join([]string{credential.TargetName, credential.UserName, credential.TargetAlias, credential.Comment, strconv.Itoa(int(credential.Persist)), string(credential.Blob)}, "|")
}

func portSessionNow(folder platform.PortFiles) (files, left []string) {
	for _, file := range portFilesNow(folder) {
		file = portHolder.ReplaceAllString(file, "{aside}")
		if name, content, isFile := strings.Cut(file, "="); isFile {
			file = name + "=" + portPlain(name, content)
		}
		files = append(files, file)
	}
	slices.Sort(files)
	credentials, err := winutil.ReadCredentials(portTarget)
	if !errors.Is(err, winutil.ErrCredentialNotFound) {
		port(err)
	}
	for _, credential := range credentials {
		left = append(left, portCredential(credential))
	}
	slices.Sort(left)
	return files, left
}

func portPlain(name, content string) string {
	if !strings.HasSuffix(name, ".dpapi") {
		return content
	}
	plain, err := winutil.DPAPIUnprotect([]byte(content))
	port(err)
	return string(plain)
}

func portProtectInside(saved string) string {
	var fields map[string]any
	if json.Unmarshal([]byte(saved), &fields) != nil {
		return saved
	}
	files, _ := fields["authFiles"].(map[string]any)
	for name, content := range files {
		text, _ := content.(string)
		plain, err := base64.StdEncoding.DecodeString(text)
		if err != nil || len(plain) == 0 || !strings.HasSuffix(name, ".dpapi") {
			continue
		}
		data, err := winutil.DPAPIProtect(plain)
		port(err)
		files[name] = base64.StdEncoding.EncodeToString(data)
	}
	data, err := json.Marshal(fields)
	port(err)
	return string(data)
}

func portSessionProblem(folder platform.PortFiles, err error) string {
	if err == nil {
		return ""
	}
	var syntax *json.SyntaxError
	var kind *json.UnmarshalTypeError
	var text base64.CorruptInputError
	if errors.As(err, &syntax) || errors.As(err, &kind) || errors.As(err, &text) {
		return "not valid"
	}
	problem := portCause(folder, err)
	if strings.HasPrefix(problem, "saved account ") {
		return "NotFound"
	}
	problem = strings.TrimPrefix(problem, `read saved session for account "`+portAccount+`": `)
	return strings.TrimSuffix(problem, "; encrypted recovery saved at ")
}
