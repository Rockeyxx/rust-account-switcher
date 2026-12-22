package accountstore

import (
	"slices"
	"sync"
)

var (
	portMutex sync.Mutex

	// PortRecords are the made-up accounts. A door may set them. This Steam ID belongs to nobody,
	// because the account number in it is 0.
	PortRecords = []Record{{SteamID64: "76561197960265728", AccountName: "test_one", PersonaName: "Test One"}}
)

func portIndex(steamID64 string) int {
	return slices.IndexFunc(PortRecords, func(r Record) bool { return r.SteamID64 == steamID64 })
}

func Get(steamID64 string) (Record, bool, error) {
	portMutex.Lock()
	defer portMutex.Unlock()
	if i := portIndex(steamID64); i >= 0 {
		return PortRecords[i], true, nil
	}
	return Record{}, false, nil
}

func Remove(steamID64 string) error {
	portMutex.Lock()
	defer portMutex.Unlock()
	if i := portIndex(steamID64); i >= 0 {
		PortRecords = slices.Delete(PortRecords, i, i+1)
	}
	return nil
}

func Upsert(rec Record) (changed bool, err error) {
	portMutex.Lock()
	defer portMutex.Unlock()
	i := portIndex(rec.SteamID64)
	if i < 0 {
		PortRecords = append(PortRecords, rec)
		return true, nil
	}
	changed = PortRecords[i] != rec
	PortRecords[i] = rec
	return changed, nil
}
