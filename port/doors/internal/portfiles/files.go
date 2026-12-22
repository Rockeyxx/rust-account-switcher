// Package portfiles lets doors call functions that work with files. On the Rust side,
// crates/core/tests/port_cases/folder.rs does the same.
package portfiles

import (
	"errors"
	"io/fs"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"syscall"
)

// In writes the files into a new folder, calls the function and returns what is there afterwards.
//
// A name that ends with a slash is a folder. Generated names can lead out of the new folder, and
// then nothing is called.
func In(files map[string]string, names []string, call func(paths []string)) map[string]string {
	root, err := os.MkdirTemp("", "port-files-")
	if err != nil {
		panic(err)
	}
	defer os.RemoveAll(root)

	for name, text := range files {
		if !filepath.IsLocal(name) {
			return nil
		}
		path := filepath.Join(root, filepath.FromSlash(name))
		if strings.HasSuffix(name, "/") {
			must(os.MkdirAll(path, 0o755))
			continue
		}
		must(os.MkdirAll(filepath.Dir(path), 0o755))
		must(os.WriteFile(path, []byte(text), 0o644))
	}
	var paths []string
	for _, name := range names {
		if !filepath.IsLocal(name) {
			return nil
		}
		// Not filepath.Join, because it would clean the name.
		paths = append(paths, root+string(filepath.Separator)+filepath.FromSlash(name))
	}
	call(paths)
	return Read(root)
}

// Inside cuts the folder of the test off a path.
func Inside(root, path string) string {
	inside, err := filepath.Rel(root, path)
	must(err)
	return filepath.ToSlash(inside)
}

// Read returns the files of a folder with their contents. Folders end with a slash.
func Read(root string) map[string]string {
	found := map[string]string{}
	must(filepath.WalkDir(root, func(path string, entry fs.DirEntry, err error) error {
		if err != nil || path == root {
			return err
		}
		name := Inside(root, path)
		if entry.IsDir() {
			found[name+"/"] = ""
			return nil
		}
		text, err := os.ReadFile(path)
		found[name] = string(text)
		return err
	}))
	return found
}

// Generated names can be ones that the system refuses.
func must(err error) {
	if err != nil {
		panic(err)
	}
}

// Cause names what an error means, as Cause in crates/core/src/error.rs does. Texts of the system
// cannot be compared, because Wine has other ones than Windows.
func Cause(err error) string {
	if err == nil {
		return ""
	}
	// When a file is in the place of a folder, MkdirAll makes an error of its own. It has the number
	// that Windows uses for a missing folder, but Windows itself says that the file exists.
	var path *fs.PathError
	if errors.As(err, &path) && path.Op == "mkdir" && path.Err == syscall.ENOTDIR {
		return "Other"
	}
	var number syscall.Errno
	if errors.As(err, &number) {
		causes := map[syscall.Errno]string{
			2: "NotFound", 1: "AccessDenied", 13: "AccessDenied", 16: "Locked", 26: "Locked",
			28: "DiskFull", 122: "DiskFull",
		}
		if runtime.GOOS == "windows" {
			causes = map[syscall.Errno]string{
				2: "NotFound", 3: "NotFound", 5: "AccessDenied", 32: "Locked", 33: "Locked",
				39: "DiskFull", 112: "DiskFull", 740: "ElevationRequired",
			}
		}
		if cause, known := causes[number]; known {
			return cause
		}
	}
	return "Other"
}
