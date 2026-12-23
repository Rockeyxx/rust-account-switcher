package basic

import (
	"bytes"
	"io/fs"
	"os"
	"path/filepath"

	"TcNo-Acc-Switcher/internal/platform"
)

// newPortPictures puts the test folder in the place of `{root}` in the files too, because Origin's
// files have the path of the picture in them.
func newPortPictures(files []string, variables map[string]string) platform.PortFiles {
	folder := platform.NewPortFiles(files)
	root := folder.In(platform.PortRoot)
	port(filepath.WalkDir(root, func(path string, entry fs.DirEntry, err error) error {
		port(err)
		if entry.IsDir() {
			return nil
		}
		content, err := os.ReadFile(path)
		port(err)
		if !bytes.Contains(content, []byte(platform.PortRoot)) {
			return nil
		}
		return os.WriteFile(path, bytes.ReplaceAll(content, []byte(platform.PortRoot), []byte(root)), 0o600)
	}))
	platform.PortEnvironment(folder.InAll(variables))
	return folder
}

// PortSaveProfileImage takes the recipe from Platforms.json. It returns the file or the address that
// TcNo would copy or load.
//
//port:only-inputs
func PortSaveProfileImage(key string, files []string, variables map[string]string, launcher, id string) string {
	folder := newPortPictures(files, variables)
	defer folder.Remove()
	defer closeSharedLevelDBHandles("test")
	descriptor, err := readDescriptor(key)
	port(err)
	launcher = folder.In(launcher)
	PortPicture = ""
	port(saveProfileImage(descriptor, key, launcher, id, platform.PathTokenContext{PlatformFolder: launcher}))
	return folder.Out(PortPicture)
}

// PortPlatformSuggestedSaveName takes the recipe from Platforms.json.
//
//port:only-inputs
func PortPlatformSuggestedSaveName(key string, files []string, variables map[string]string, launcher string) (name, problem string) {
	folder := newPortPictures(files, variables)
	defer folder.Remove()
	defer closeSharedLevelDBHandles("test")
	launcher = folder.In(launcher)
	name, _, err := platformSuggestedSaveName(key, launcher, platform.PathTokenContext{PlatformFolder: launcher})
	return folder.Out(name), portIDProblem(folder, err)
}

//port:only-inputs
func PortProfilePicFromFile(files []string, variables map[string]string, pattern, regex string) string {
	folder := newPortPictures(files, variables)
	defer folder.Remove()
	// An expression that is not valid finds nothing.
	path, _ := profilePicFromFile(folder.In(pattern), regex, "", platform.PathTokenContext{})
	return folder.Out(path)
}

//port:only-inputs
func PortProfilePicPathResolved(files []string, variables map[string]string, path, launcher, id string) string {
	folder := newPortPictures(files, variables)
	defer folder.Remove()
	launcher = folder.In(launcher)
	context := platform.PathTokenContext{PlatformFolder: launcher, UniqueID: id}
	return folder.Out(profilePicPathResolved(folder.In(path), launcher, context))
}

// PortPlatformProfileImagesSavedPerAccount has no inputs, because RASwitcher reads a picture only while
// it saves the login, and never from a saved one.
//
//port:only-inputs
func PortPlatformProfileImagesSavedPerAccount(key string) bool {
	return platformProfileImagesSavedPerAccount(key)
}
