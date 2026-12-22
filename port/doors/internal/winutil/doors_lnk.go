package winutil

import "encoding/hex"

// These doors get the bytes of a shortcut as hexadecimal numbers.

//port:only-inputs
func PortDecodeANSIString(data string) string { return decodeANSIString(portBytes(data)) }

//port:only-inputs
func PortReadAnsiSZ(data string, off, lim int) string { return readAnsiSZ(portBytes(data), off, lim) }

//port:only-inputs
func PortReadUTF16Z(data string, off, lim int) string { return readUTF16Z(portBytes(data), off, lim) }

//port:only-inputs
func PortPathFromLinkInfo(data string) string { return pathFromLinkInfo(portBytes(data)) }

//port:only-inputs
func PortParseLnk(data string) (target, arguments, icon string, err error) {
	return parseLnk(portBytes(data))
}

//port:only-inputs
func PortParseLnkDetails(data string) (target, arguments, folder, icon string, err error) {
	d, err := parseLnkDetails(portBytes(data))
	return d.Target, d.Arguments, d.WorkingDir, d.IconLocation, err
}

func portBytes(data string) []byte {
	raw, err := hex.DecodeString(data)
	if err != nil {
		return nil // a generated text
	}
	return raw
}
