package winutil

import "encoding/hex"

// PortHexEncodeBinary gets the bytes as hexadecimal numbers.
//
//port:only-inputs
func PortHexEncodeBinary(data string) (string, error) {
	raw, err := hex.DecodeString(data)
	return HexEncodeBinary(raw), err
}
