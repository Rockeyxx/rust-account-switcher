package winutil

import (
	"encoding/hex"
	"errors"
	"fmt"
	"strconv"

	"golang.org/x/sys/windows/registry"
)

var portHives = map[registry.Key]string{
	registry.CLASSES_ROOT: "ClassesRoot", registry.CURRENT_CONFIG: "CurrentConfig",
	registry.CURRENT_USER: "CurrentUser", registry.LOCAL_MACHINE: "LocalMachine", registry.USERS: "Users",
}

func PortParseRegistryPath(encoded string) (hive, key, value string, kind uint32, err error) {
	k, key, value, kind, err := parseRegistryPath(encoded)
	return portHives[k], key, value, kind, err
}

func PortParseHiveSubKeyPath(path string) (hive, key string, err error) {
	k, key, err := parseHiveSubKeyPath(path)
	return portHives[k], key, err
}

func PortParseHexString(text string) (string, error) {
	data, err := parseHexString(text)
	return hex.EncodeToString(data), portInvalid(err)
}

func PortCoerceToUint32(text string) (uint32, error) {
	number, err := coerceToUint32(text)
	return number, portInvalid(err)
}

// PortCoerceToUint64 returns text, because JSON readers round large numbers.
func PortCoerceToUint64(text string) (string, error) {
	number, err := coerceToUint64(text)
	return strconv.FormatUint(number, 10), portInvalid(err)
}

func PortCoerceToBinary(text string) (string, error) {
	data, err := coerceToBinary(text)
	return hex.EncodeToString(data), portInvalid(err)
}

// PortFormatRegistryValue gets a number as text, and binary data as hexadecimal numbers.
//
//port:only-inputs
func PortFormatRegistryValue(kind uint32, data string) (string, error) {
	switch kind {
	case registry.SZ:
		return formatRegistryValue(data), nil
	case registry.DWORD:
		number, err := strconv.ParseUint(data, 10, 32)
		return formatRegistryValue(uint32(number)), err
	case registry.QWORD:
		number, err := strconv.ParseUint(data, 10, 64)
		return formatRegistryValue(number), err
	case registry.BINARY:
		raw, err := hex.DecodeString(data)
		return formatRegistryValue(raw), err
	}
	return "", fmt.Errorf("unknown kind %d", kind)
}

// PortRegistryRoundTrip writes a saved value into Wine's registry and reads it back. `exists` is
// false if TcNo has deleted the value instead.
//
//port:only-inputs
func PortRegistryRoundTrip(kind uint32, text string) (exists bool, back string, backKind uint32, err error) {
	const place = `HKCU\Software\Port Test:Value`
	if err := RegistryWrite(place, "from before"); err != nil {
		return false, "", 0, err
	}
	if err := RegistryWriteHint(place, text, kind); err != nil {
		return false, "", 0, errors.New("invalid")
	}
	value, backKind, err := RegistryRead(place)
	if RegistryDeleteIsNotExist(err) {
		return false, "", 0, nil
	}
	return true, formatRegistryValue(value), backKind, err
}

// The texts of Go's libraries are not compared.
func portInvalid(err error) error {
	if err == nil {
		return nil
	}
	return errors.New("invalid")
}
