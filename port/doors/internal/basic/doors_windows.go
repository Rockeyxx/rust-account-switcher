package basic

import (
	"encoding/hex"
	"slices"
	"strconv"
	"strings"

	"TcNo-Acc-Switcher/internal/winutil"

	"golang.org/x/sys/windows/registry"
)

// All registry values of a recorded call are below this key.
const portKey = `Software\Port Flow`

// portRegistry writes values into Wine's registry. Each one is `<key>:<name>=<type>:<data>`, with
// the key below portKey. The data of types 1, 2 and 4 is text, and of the others hexadecimal.
func portRegistry(values []string) {
	portClearRegistry()
	for _, value := range values {
		place, value, _ := strings.Cut(value, "=")
		at := strings.LastIndex(place, ":")
		key, _, err := registry.CreateKey(registry.CURRENT_USER, portKey+`\`+place[:at], registry.SET_VALUE)
		port(err)
		name := place[at+1:]
		kind, data, _ := strings.Cut(value, ":")
		switch kind {
		case "1":
			err = key.SetStringValue(name, data)
		case "2":
			err = key.SetExpandStringValue(name, data)
		case "4":
			number, wrong := strconv.ParseUint(data, 10, 32)
			port(wrong)
			err = key.SetDWordValue(name, uint32(number))
		case "3":
			raw, wrong := hex.DecodeString(data)
			port(wrong)
			err = key.SetBinaryValue(name, raw)
		default:
			panic(value)
		}
		port(err)
		port(key.Close())
	}
}

func portClearRegistry() {
	if err := portDeleteKey(portKey); err != nil && err != registry.ErrNotExist {
		panic(err)
	}
}

func portDeleteKey(path string) error {
	for _, name := range portKeysBelow(path) {
		port(portDeleteKey(path + `\` + name))
	}
	return registry.DeleteKey(registry.CURRENT_USER, path)
}

func portKeysBelow(path string) []string {
	key, err := registry.OpenKey(registry.CURRENT_USER, path, registry.ENUMERATE_SUB_KEYS)
	if err != nil {
		return nil
	}
	defer key.Close()
	names, err := key.ReadSubKeyNames(0)
	port(err)
	return names
}

// portRegistryNow returns all values as portRegistry takes them, but the data as TcNo saves it.
func portRegistryNow() []string {
	found := []string{}
	var read func(path string)
	read = func(path string) {
		values, err := winutil.RegistryReadAllValuesInKey(`HKCU\` + path)
		if err != nil {
			return
		}
		for name, value := range values {
			inside := strings.TrimPrefix(strings.TrimPrefix(path, portKey), `\`)
			kind := strconv.FormatUint(uint64(value.Typ), 10)
			found = append(found, inside+":"+name+"="+kind+":"+registryValueStringForDump(value.Val))
		}
		for _, name := range portKeysBelow(path) {
			read(path + `\` + name)
		}
	}
	read(portKey)
	slices.Sort(found)
	return found
}
