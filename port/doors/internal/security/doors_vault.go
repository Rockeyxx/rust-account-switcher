package security

import (
	"archive/tar"
	"bytes"
	"compress/gzip"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"strings"
	"time"
)

// rust-anything calls only public functions. Both doors take a list of files as JSON, so that a
// recording needs no folder, and return what came out as a list. The words of a system error differ
// between systems, so only the refusal of a path keeps its text.

type portFile struct {
	Name string
	// "file", "dir", "symlink" or "link"
	Kind string
	Text string
	// Nanoseconds since 1970
	Time int64
	Mode int64
}

// PortPackDir writes the files into a folder, packs it and lists the archive.
//
//port:only-inputs
func PortPackDir(files string) ([]string, error) {
	dir, err := os.MkdirTemp("", "pack")
	if err != nil {
		return nil, err
	}
	defer os.RemoveAll(dir)
	list, err := portFiles(files)
	if err != nil {
		return nil, err
	}
	for _, f := range list {
		path := filepath.Join(dir, filepath.FromSlash(f.Name))
		if f.Kind == "dir" {
			err = os.MkdirAll(path, 0o755)
		} else if err = os.MkdirAll(filepath.Dir(path), 0o755); err == nil {
			err = os.WriteFile(path, []byte(f.Text), 0o600)
		}
		if err != nil {
			return nil, err
		}
	}
	// A folder gets a new time with every file in it, so times come last and from the inside.
	for i := len(list) - 1; i >= 0; i-- {
		path := filepath.Join(dir, filepath.FromSlash(list[i].Name))
		if err := os.Chtimes(path, time.Unix(0, list[i].Time), time.Unix(0, list[i].Time)); err != nil {
			return nil, err
		}
		if err := os.Chmod(path, os.FileMode(list[i].Mode)); err != nil {
			return nil, err
		}
	}
	packed, err := packDir(dir)
	if err != nil {
		return nil, errors.New("cannot be packed")
	}
	gz, err := gzip.NewReader(bytes.NewReader(packed))
	if err != nil {
		return nil, err
	}
	tr := tar.NewReader(gz)
	out := []string{}
	for {
		h, err := tr.Next()
		if errors.Is(err, io.EOF) {
			return out, nil
		}
		if err != nil {
			return nil, err
		}
		text, err := io.ReadAll(tr)
		if err != nil {
			return nil, err
		}
		out = append(out, fmt.Sprintf("%c %o %d %s %s", h.Typeflag, h.Mode, h.ModTime.Unix(), h.Name, text))
	}
}

// PortUnpackDir makes an archive with these entries, unpacks it and lists the folder.
//
//port:only-inputs
func PortUnpackDir(files string) ([]string, error) {
	list, err := portFiles(files)
	if err != nil {
		return nil, err
	}
	kinds := map[string]byte{"file": tar.TypeReg, "dir": tar.TypeDir, "symlink": tar.TypeSymlink, "link": tar.TypeLink}
	var buf bytes.Buffer
	gz := gzip.NewWriter(&buf)
	tw := tar.NewWriter(gz)
	for _, f := range list {
		h := &tar.Header{Name: f.Name, Typeflag: kinds[f.Kind], Mode: f.Mode, ModTime: time.Unix(0, f.Time)}
		if f.Kind == "file" {
			h.Size = int64(len(f.Text))
		} else if f.Kind != "dir" {
			h.Linkname = f.Text
		}
		if err := tw.WriteHeader(h); err != nil {
			return nil, err
		}
		if f.Kind == "file" {
			if _, err := tw.Write([]byte(f.Text)); err != nil {
				return nil, err
			}
		}
	}
	if err := tw.Close(); err != nil {
		return nil, err
	}
	if err := gz.Close(); err != nil {
		return nil, err
	}
	dir, err := os.MkdirTemp("", "unpack")
	if err != nil {
		return nil, err
	}
	defer os.RemoveAll(dir)
	dest := filepath.Join(dir, "login")
	if err := unpackDir(buf.Bytes(), dest); err != nil {
		if strings.HasPrefix(err.Error(), "unsafe path") {
			return nil, err
		}
		return nil, errors.New("cannot be unpacked")
	}
	out := []string{}
	err = filepath.WalkDir(dest, func(path string, de os.DirEntry, err error) error {
		if err != nil || path == dest {
			return nil
		}
		rel, _ := filepath.Rel(dest, path)
		if de.IsDir() {
			out = append(out, "dir "+filepath.ToSlash(rel))
			return nil
		}
		text, err := os.ReadFile(path)
		out = append(out, "file "+filepath.ToSlash(rel)+" "+string(text))
		return err
	})
	return out, err
}

func portFiles(files string) ([]portFile, error) {
	var list []portFile
	if err := json.Unmarshal([]byte(files), &list); err != nil {
		return nil, errors.New("not a list of files")
	}
	return list, nil
}
