package sqliteread

import (
	"encoding/hex"
	"errors"
	"io/fs"
	"strings"

	"TcNo-Acc-Switcher/internal/platform"
)

// PortQueryScalar gets the files of the test folder. A database is there as a copy, see
// platform.NewPortFiles.
//
//port:only-inputs
func PortQueryScalar(files []string, database, query string) (value, problem string) {
	folder := platform.NewPortFiles(files)
	defer folder.Remove()
	value, err := QueryScalar(folder.In(database), query)
	return strings.ToValidUTF8(value, "\uFFFD"), portProblem(err)
}

// portProblem takes away the words of the system, and the query in Go's quotes.
func portProblem(err error) string {
	var missing *fs.PathError
	if err == nil {
		return ""
	}
	if errors.As(err, &missing) {
		return "open database"
	}
	for _, start := range []string{"read header", "unsupported query"} {
		if strings.HasPrefix(err.Error(), start) {
			return start
		}
	}
	return err.Error()
}

func PortParseQuery(q string) (column, table, where, literal string, quoted bool, problem string) {
	parsed, err := parseQuery(q)
	return parsed.column, parsed.table, parsed.where, parsed.literal, parsed.quoted, portProblem(err)
}

// PortParseColumns returns the letter of the affinity in front of each name.
func PortParseColumns(sql string) (columns []string, rowid int, err error) {
	info := tableInfo{rowidAlias: -1}
	if err := parseColumns(sql, &info); err != nil {
		return nil, -1, err
	}
	for i, name := range info.columns {
		columns = append(columns, string(info.affinity[i])+" "+name)
	}
	return columns, info.rowidAlias, nil
}

func PortAffinityOf(declared string) string { return string(affinityOf(declared)) }

//port:only-inputs
func PortVarint(bytes string) (number int64, size int, ok bool) {
	return varint(portBytes(bytes))
}

// PortDecodeRecord gets the bytes of a row as hex, and returns its values as text.
//
//port:only-inputs
func PortDecodeRecord(row string) (values []string, err error) {
	decoded, err := decodeRecord(portBytes(row))
	if err != nil {
		return nil, err
	}
	for _, v := range decoded {
		values = append(values, []string{"null", "int", "real", "text", "blob"}[v.kind]+" "+strings.ToValidUTF8(asText(v), "\uFFFD"))
	}
	return values, nil
}

func portBytes(text string) []byte {
	bytes, err := hex.DecodeString(text)
	if err != nil {
		panic(err)
	}
	return bytes
}
