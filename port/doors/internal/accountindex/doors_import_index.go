package accountindex

import (
	"encoding/json"
	"errors"
	"os"
	"path/filepath"
)

// PortReadFile returns the accounts of a list, because RASwitcher does not write a new list.
func PortReadFile(text string) (map[string]string, error) {
	folder, err := os.MkdirTemp("", "index-")
	if err != nil {
		panic(err)
	}
	defer os.RemoveAll(folder)
	path := filepath.Join(folder, "ids.json")
	if err := os.WriteFile(path, []byte(text), 0o600); err != nil {
		panic(err)
	}
	data, err := ReadFile(path)
	if err != nil {
		return nil, err
	}
	var list struct {
		IDs      map[string]string `json:"ids"`
		LastUsed map[string]string `json:"lastused"`
	}
	if json.Unmarshal(data, &list) != nil {
		return nil, errors.New("invalid")
	}
	if list.IDs == nil {
		return map[string]string{}, nil // as readIdsFile does
	}
	return list.IDs, nil
}
