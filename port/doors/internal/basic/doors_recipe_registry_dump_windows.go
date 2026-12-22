package basic

import (
	"encoding/hex"
	"errors"
	"strings"

	"TcNo-Acc-Switcher/internal/winutil"

	"golang.org/x/sys/windows/registry"
)

func PortParseHexReg(text string) (string, error) {
	data, err := parseHexReg(text)
	if err != nil {
		return "", errors.New("invalid")
	}
	return hex.EncodeToString(data), nil
}

// PortWriteRegistryFromRegDump writes an entry into Wine's registry and returns all values of the
// key. `Old` and `LastLogin_old` are there from before.
//
//port:only-inputs
func PortWriteRegistryFromRegDump(place, entry string) (after, problem string) {
	const path = `Software\Port Dump`
	_ = registry.DeleteKey(registry.CURRENT_USER, path)
	for _, name := range []string{"Old", "LastLogin_old"} {
		if err := winutil.RegistryWrite(`HKCU\`+path+":"+name, "from before"); err != nil {
			panic(err)
		}
	}
	err := writeRegistryFromRegDump(place, portDump(`{"x":` + entry + `}`)["x"])
	if err != nil {
		problem = "invalid"
		if text := err.Error(); strings.HasPrefix(text, "registry dump") || strings.HasPrefix(text, "winutil") {
			problem = text
		}
	}
	values, err := winutil.RegistryReadAllValuesInKey(`HKCU\` + path)
	if err != nil {
		panic(err)
	}
	entries := map[string]regDumpEntry{}
	for name, value := range values {
		entries[name] = regDumpEntry{V: registryValueStringForDump(value.Val), T: value.Typ}
	}
	return portJSON(entries), problem
}
