package basic

import (
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"

	"TcNo-Acc-Switcher/internal/platform"
)

// PortRiotClientValue asks a made-up Riot Client, which gives this answer to every question. In the
// files, `{port}` is its port. It returns the value, and what was asked with which password.
//
//port:only-inputs
func PortRiotClientValue(files []string, variables map[string]string, reference, id string, status int, answer string) (value, asked, problem string) {
	client := httptest.NewTLSServer(http.HandlerFunc(func(writer http.ResponseWriter, request *http.Request) {
		user, password, _ := request.BasicAuth()
		asked = user + ":" + password + " " + request.URL.RequestURI()
		writer.WriteHeader(status)
		_, err := writer.Write([]byte(answer))
		port(err)
	}))
	defer client.Close()
	folder := platform.NewPortFiles(files)
	defer folder.Remove()
	number := client.URL[strings.LastIndex(client.URL, ":")+1:]
	port(filepath.WalkDir(folder.In(platform.PortRoot), func(path string, entry os.DirEntry, err error) error {
		port(err)
		if entry.IsDir() {
			return nil
		}
		content, err := os.ReadFile(path)
		port(err)
		return os.WriteFile(path, []byte(strings.ReplaceAll(string(content), "{port}", number)), 0o600)
	}))
	platform.PortEnvironment(folder.InAll(variables))
	value, err := resolveRiotClientAPIValue(reference, "", platform.PathTokenContext{UniqueID: id})
	problem = portCause(folder, err)
	if err != nil && status != http.StatusOK && asked != "" {
		problem = "no answer"
	}
	return value, asked, problem
}
