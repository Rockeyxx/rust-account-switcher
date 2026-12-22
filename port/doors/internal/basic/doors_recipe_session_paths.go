package basic

import (
	"errors"
	"fmt"
	"io/fs"
	"os"
	"path/filepath"
	"slices"
	"strings"

	"TcNo-Acc-Switcher/internal/platform"
	"TcNo-Acc-Switcher/internal/portfiles"
)

// PortSessionPaths does several steps with the same folders, and returns what each one said and
// left on the disk. The steps are:
//   - prepare, move, restore, revert, discard. Each works on what the ones before it returned.
//   - plan:<path>|<backup> replaces the prepared folders by this one, and adds to those of a plan
//     just before it. {prefix} is the start of a holder's name.
//   - write:<file> and remove:<path>. {0} is the first holder that was prepared.
//
//port:only-inputs
func PortSessionPaths(files []string, variables map[string]string, clear, caches []string, launcher string, protected, steps []string) []string {
	folder := platform.NewPortFiles(files)
	defer folder.Remove()
	platform.PortEnvironment(folder.InAll(variables))
	inAll := func(texts []string) (real []string) {
		for _, text := range texts {
			real = append(real, folder.In(text))
		}
		return real
	}
	flow := FlowContext{Folder: folder.In(launcher)}
	flow.Descriptor.PathListToClear = inAll(clear)
	flow.Descriptor.Extras.CachePaths = inAll(caches)

	const prefix = ".tcno-session-reset-"
	var backups, restored []sessionPathBackup
	// Each name of a holder with its sign.
	var names []string
	remember := func() {
		for _, backup := range backups {
			holder := filepath.Base(filepath.Dir(backup.Backup))
			if strings.HasPrefix(holder, prefix) && !slices.Contains(names, holder) {
				names = append(names, holder, fmt.Sprintf("{%d}", len(names)/2))
			}
		}
	}
	in := func(text string) string {
		for i := 0; i < len(names); i += 2 {
			text = strings.ReplaceAll(text, names[i+1], names[i])
		}
		return filepath.FromSlash(strings.ReplaceAll(folder.In(text), "{prefix}", prefix))
	}
	out := func(text string) string {
		return strings.NewReplacer(append(slices.Clone(names), prefix, "{prefix}", `\`, "/")...).Replace(folder.Out(text))
	}

	said := []string{}
	planned := false
	for _, step := range steps {
		var err error
		name, argument, _ := strings.Cut(step, ":")
		result := ""
		switch name {
		case "prepare":
			backups, err = prepareSessionPaths(flow, inAll(protected))
			remember()
			for _, backup := range backups {
				result += " " + out(backup.Path) + "|" + out(backup.Backup)
			}
		case "plan":
			if !planned {
				backups = nil
			}
			path, backup, _ := strings.Cut(in(argument), "|")
			backups = append(backups, sessionPathBackup{Path: path, Backup: backup})
		case "move":
			err = moveSessionPaths(backups)
		case "restore":
			restored, err = restoreSessionPathsTracked(backups)
			for _, backup := range restored {
				result += " " + out(backup.Path)
			}
		case "revert":
			err = revertRestoredSessionPaths(restored)
		case "discard":
			err = discardSessionPaths(backups)
		case "write":
			file := in(argument)
			port(os.MkdirAll(filepath.Dir(file), 0o700))
			port(os.WriteFile(file, []byte("new"), 0o600))
		case "remove":
			port(os.RemoveAll(in(argument)))
		default:
			panic(step)
		}
		planned = name == "plan"
		if err != nil {
			// Rust returns only the first error.
			first, _, _ := strings.Cut(err.Error(), "\n")
			if system := (*os.LinkError)(nil); errors.As(err, &system) {
				// The rest is the text of the system.
				first, _, _ = strings.Cut(first, ": rename ")
				first += ": " + portfiles.Cause(system)
			}
			result += " " + out(first)
		}
		said = append(said, name+":"+result, strings.Join(portAllFiles(folder.In(platform.PortRoot), out), " "))
	}
	return said
}

func portAllFiles(root string, out func(string) string) (found []string) {
	port(filepath.WalkDir(root, func(path string, entry fs.DirEntry, err error) error {
		port(err)
		name, err := filepath.Rel(root, path)
		port(err)
		if entry.IsDir() {
			found = append(found, out(name)+"/")
			return nil
		}
		content, err := os.ReadFile(path)
		port(err)
		found = append(found, out(name)+"="+string(content))
		return nil
	}))
	slices.Sort(found)
	return found
}

func port(err error) {
	if err != nil {
		panic(err)
	}
}

// PortValidateSessionDirectoryName has no inputs, because PortSessionPaths compares it.
//
//port:only-inputs
func PortValidateSessionDirectoryName(path string) error { return validateSessionDirectoryName(path) }
