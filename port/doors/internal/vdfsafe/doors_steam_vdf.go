package vdfsafe

import "github.com/Jleagle/steam-go/steamvdf"

// PortEntry is one line of the tree that ReadBytes returns.
type PortEntry struct {
	Depth int
	Key   string
	Value string
}

// PortReadBytes returns the tree as a list. The words of the library are not TcNo's.
//
//port:only-inputs
func PortReadBytes(text string) (entries []PortEntry, problem string) {
	kv, err := ReadBytes([]byte(text))
	if err != nil {
		return nil, "invalid"
	}
	entries = []PortEntry{}
	var add func(kv steamvdf.KeyValue, depth int)
	add = func(kv steamvdf.KeyValue, depth int) {
		entries = append(entries, PortEntry{depth, kv.Key, kv.Value})
		for _, child := range kv.Children {
			add(child, depth+1)
		}
	}
	add(kv, 0)
	return entries, ""
}
