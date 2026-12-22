package basic

import (
	"strings"

	"TcNo-Acc-Switcher/internal/platform"

	"github.com/syndtr/goleveldb/leveldb"
	"github.com/syndtr/goleveldb/leveldb/storage"
)

func PortParseLevelDBReference(raw string) (path, key, jsonPath string, err error) {
	reference, err := parseLevelDBReference(raw)
	return reference.Path, reference.Key, reference.JSONPath, err
}

// PortResolveLevelDBReference gets the files of the test folder.
//
//port:only-inputs
func PortResolveLevelDBReference(files []string, reference string) (value, problem string) {
	folder := platform.NewPortFiles(files)
	defer folder.Remove()
	defer closeSharedLevelDBHandles("test")
	value, err := resolveLevelDBReference(folder.In(reference), platform.PathTokenContext{})
	if problem = portProblem(err); problem != "" && problem != "read leveldb key" {
		// The other texts are those of the library.
		problem = "open leveldb"
	}
	return strings.ToValidUTF8(value, "\uFFFD"), problem
}

// PortFindCompatibleLevelDBKey gets the keys that are in the database.
//
//port:only-inputs
func PortFindCompatibleLevelDBKey(keys []string, requested string) (key string, found bool) {
	db, err := leveldb.Open(storage.NewMemStorage(), nil)
	if err != nil {
		panic(err)
	}
	defer db.Close()
	for _, key := range keys {
		if err := db.Put([]byte(key), nil, nil); err != nil {
			panic(err)
		}
	}
	match, found := findCompatibleLevelDBKey(db, []byte(requested))
	return string(match), found
}

func PortNormalizeLevelDBKey(key string) string { return string(normalizeLevelDBKey([]byte(key))) }

// PortPreviewLevelDBValue is not ported and has no inputs. It shortens a text for TcNo's log.
//
//port:only-inputs
func PortPreviewLevelDBValue(s string) string { return previewLevelDBValue(s) }
