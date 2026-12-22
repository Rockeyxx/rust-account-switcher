package fsutil

import (
	"os"
	"syscall"

	"TcNo-Acc-Switcher/internal/portfiles"
)

//port:only-inputs
func PortWriteFileAtomic(files map[string]string, path, text string) (after map[string]string, cause string) {
	after = portfiles.In(files, []string{path}, func(paths []string) {
		cause = portfiles.Cause(WriteFileAtomic(paths[0], []byte(text), 0o644))
	})
	return after, cause
}

//port:only-inputs
func PortReadFileWithRetry(files map[string]string, path string) (text, cause string) {
	portfiles.In(files, []string{path}, func(paths []string) {
		data, err := ReadFileWithRetry(paths[0])
		text, cause = string(data), portfiles.Cause(err)
	})
	return text, cause
}

//port:only-inputs
func PortRemoveAllWithRetry(files map[string]string, path string) (after map[string]string, cause string) {
	after = portfiles.In(files, []string{path}, func(paths []string) {
		cause = portfiles.Cause(RemoveAllWithRetry(paths[0], 0, os.RemoveAll))
	})
	return after, cause
}

// PortRenameWithRetry fails once with each of these numbers and then succeeds.
//
//port:only-inputs
func PortRenameWithRetry(failures []uint32) (attempts int, cause string) {
	err := renameWithRetry("old", "new", func(string, string) error {
		attempts++
		return failure(failures, attempts)
	})
	return attempts, portfiles.Cause(err)
}

// PortReadWithRetry fails once with each of these numbers and then succeeds.
//
//port:only-inputs
func PortReadWithRetry(failures []uint32) (attempts int, cause string) {
	_, err := readWithRetry("file", func(string) ([]byte, error) {
		attempts++
		return nil, failure(failures, attempts)
	})
	return attempts, portfiles.Cause(err)
}

func failure(failures []uint32, attempt int) error {
	if attempt > len(failures) {
		return nil
	}
	return &os.PathError{Op: "open", Path: "file", Err: syscall.Errno(failures[attempt-1])}
}
