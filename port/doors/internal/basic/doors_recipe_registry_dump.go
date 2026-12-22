package basic

import (
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"strconv"

	"TcNo-Acc-Switcher/internal/winutil"
)

// The dumps are texts of JSON in the calls, because their type is private and holds itself.

//port:only-inputs
func PortRegDumpFromJSON(dump string) (string, error) {
	entries, err := regDumpFromJSON([]byte(dump))
	if err != nil {
		return "", errors.New("invalid")
	}
	return portJSON(entries), nil
}

//port:only-inputs
func PortRegDumpLookup(dump, place string) (entry string, found bool) {
	found_, found := regDumpLookup(portDump(dump), place)
	return portJSON(found_), found
}

//port:only-inputs
func PortFirstValueNameMatchingGlob(names []string, pattern string) string {
	values := map[string]regDumpEntry{}
	for _, name := range names {
		values[name] = regDumpEntry{}
	}
	return firstValueNameMatchingGlob(values, pattern)
}

// PortRegistryValueStringForDump gets a number as text, and binary data as hexadecimal numbers.
//
//port:only-inputs
func PortRegistryValueStringForDump(kind uint32, data string) (string, error) {
	switch kind {
	case winutil.RegValueTypeDWORD:
		number, err := strconv.ParseUint(data, 10, 32)
		return registryValueStringForDump(uint32(number)), err
	case winutil.RegValueTypeQWORD:
		number, err := strconv.ParseUint(data, 10, 64)
		return registryValueStringForDump(number), err
	case 1:
		return registryValueStringForDump(data), nil
	case 3:
		raw, err := hex.DecodeString(data)
		return registryValueStringForDump(raw), err
	}
	return "", fmt.Errorf("unknown kind %d", kind)
}

func portDump(dump string) map[string]regDumpEntry {
	entries, err := regDumpFromJSON([]byte(dump))
	if err != nil {
		panic(err)
	}
	return entries
}

func portJSON(value any) string {
	data, err := json.Marshal(value)
	if err != nil {
		panic(err)
	}
	return string(data)
}
