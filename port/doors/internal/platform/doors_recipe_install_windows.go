package platform

import (
	"encoding/binary"
	"os"
	"path/filepath"
	"strings"

	winos "TcNo-Acc-Switcher/internal/platform/os/windows"
)

// PortProgramOfShortcut finds a program through the shortcuts with these titles. The files whose
// content is `to:<path>` become shortcuts to that path.
//
//port:only-inputs
func PortProgramOfShortcut(files []string, variables map[string]string, titles, program string) string {
	folder := NewPortFiles(files)
	defer folder.Remove()
	for _, file := range files {
		if name, content, _ := strings.Cut(file, "="); strings.HasPrefix(content, "to:") {
			target := filepath.FromSlash(folder.In(content[3:]))
			port(os.WriteFile(filepath.Join(folder.In(PortRoot), filepath.FromSlash(name)), portShortcut(target), 0o600))
		}
	}
	PortEnvironment(folder.InAll(variables))
	found, _ := winos.FindExeViaShortcuts(titles, program)
	return filepath.ToSlash(folder.Out(found))
}

// portShortcut has only what TcNo reads. `shortcut_to` in Rust makes the same one.
func portShortcut(target string) []byte {
	const infoHeader = 28
	header := make([]byte, 76)
	header[0] = 76
	copy(header[4:], []byte{1, 0x14, 2, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46})
	header[20] = 2
	path := append([]byte(target), 0, 0)
	var info []byte
	for _, number := range []int{infoHeader + len(path), infoHeader, 1, 0, infoHeader, 0, infoHeader + len(target) + 1} {
		info = binary.LittleEndian.AppendUint32(info, uint32(number))
	}
	return append(append(header, info...), path...)
}
