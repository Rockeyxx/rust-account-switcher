package platform

import (
	"encoding/hex"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"time"
)

// PortRoot stands for the test folder in the arguments and results of a recorded call.
const PortRoot = "{root}"

// PortFiles is a test folder with made-up files. `Files` in
// crates/core/tests/port_cases/files.rs makes the same one for the Rust functions.
type PortFiles struct{ root string }

// NewPortFiles makes a folder with these files. Each entry is `path=content`, or `path/` for an
// empty folder. The first file is the newest, and each one after it is an hour older. The content
// `@discord/leveldb` copies a file or folder from crates/core/tests/files. A file can be damaged:
// `@battle.net/large.db|cut:900` keeps 900 bytes, and `|set:16:0d05` writes these two at byte 16.
func NewPortFiles(entries []string) PortFiles {
	root, err := os.MkdirTemp("", "files-")
	port(err)
	for i, entry := range entries {
		name, content, isFile := strings.Cut(entry, "=")
		path := filepath.Join(root, filepath.FromSlash(name))
		if !isFile {
			port(os.MkdirAll(path, 0o700))
			continue
		}
		port(os.MkdirAll(filepath.Dir(path), 0o700))
		if source, isCopy := strings.CutPrefix(content, "@"); isCopy {
			source, damages, _ := strings.Cut(source, "|")
			source = filepath.Join("/repo/crates/core/tests/files", filepath.FromSlash(source))
			if info, err := os.Stat(source); err == nil && info.IsDir() {
				port(os.CopyFS(path, os.DirFS(source)))
				continue
			}
			data, err := os.ReadFile(source)
			port(err)
			content = string(damage(data, damages))
		}
		port(os.WriteFile(path, []byte(content), 0o600))
		at := time.Date(2026, 1, 31, 0, 0, 0, 0, time.UTC).Add(-time.Duration(i) * time.Hour)
		port(os.Chtimes(path, at, at))
	}
	return PortFiles{root}
}

func damage(data []byte, damages string) []byte {
	for _, one := range strings.Split(damages, "|") {
		parts := strings.Split(one, ":")
		switch parts[0] {
		case "cut":
			length, err := strconv.Atoi(parts[1])
			port(err)
			data = data[:min(length, len(data))]
		case "set":
			at, err := strconv.Atoi(parts[1])
			port(err)
			bytes, err := hex.DecodeString(parts[2])
			port(err)
			copy(data[at:], bytes)
		}
	}
	return data
}

func port(err error) {
	if err != nil {
		panic(err)
	}
}

func (f PortFiles) Remove() { _ = os.RemoveAll(f.root) }

// In puts the real folder into an argument.
func (f PortFiles) In(text string) string { return strings.ReplaceAll(text, PortRoot, f.root) }

func (f PortFiles) InAll(texts map[string]string) map[string]string {
	real := map[string]string{}
	for name, text := range texts {
		real[name] = f.In(text)
	}
	return real
}

// Out takes the real folder out of a result, also where `%q` has written it.
func (f PortFiles) Out(text string) string {
	quoted := strings.Trim(strconv.Quote(f.root), `"`)
	return strings.ReplaceAll(strings.ReplaceAll(text, quoted, PortRoot), f.root, PortRoot)
}
