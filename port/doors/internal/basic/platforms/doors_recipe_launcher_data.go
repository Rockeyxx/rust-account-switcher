package platforms

import (
	"strings"

	"TcNo-Acc-Switcher/internal/platform"
)

// portIn calls a function that looks for files in the test folder. The texts of Go's errors about a
// pattern are not compared.
func portIn(files []string, pattern string, fallbacks []string, call func(in func(string) string, pattern string, fallbacks []string) (string, error)) (value, problem string) {
	folder := platform.NewPortFiles(files)
	defer folder.Remove()
	var real []string
	for _, fallback := range fallbacks {
		real = append(real, folder.In(fallback))
	}
	value, err := call(folder.In, folder.In(pattern), real)
	if err != nil {
		problem = err.Error()
	}
	return value, problem
}

//port:only-inputs
func PortEAImageSource(files []string, pattern, userIni string, fallbacks []string) (value, problem string) {
	return portIn(files, pattern, fallbacks, func(in func(string) string, pattern string, fallbacks []string) (string, error) {
		source, err := EAImageSource(pattern, in(userIni), fallbacks...)
		return source.RemoteURL, err
	})
}

//port:only-inputs
func PortEASuggestedName(files []string, pattern, userIni string, fallbacks []string) (value, problem string) {
	return portIn(files, pattern, fallbacks, func(in func(string) string, pattern string, fallbacks []string) (string, error) {
		return EASuggestedName(pattern, in(userIni), fallbacks...)
	})
}

//port:only-inputs
func PortEaUserIDsByRecency(files []string, pattern string) []string {
	folder := platform.NewPortFiles(files)
	defer folder.Remove()
	return append([]string{}, eaUserIDsByRecency(folder.In(pattern))...)
}

//port:only-inputs
func PortGeForceNowSuggestedName(files []string, pattern string, fallbacks []string) (value, problem string) {
	return portIn(files, pattern, fallbacks, func(_ func(string) string, pattern string, fallbacks []string) (string, error) {
		return GeForceNowSuggestedName(pattern, fallbacks...)
	})
}

//port:only-inputs
func PortRockstarImageSource(files []string, pattern string, fallbacks []string) (value, problem string) {
	return portIn(files, pattern, fallbacks, func(_ func(string) string, pattern string, fallbacks []string) (string, error) {
		source, err := RockstarImageSource(pattern, fallbacks...)
		return source.RemoteURL, err
	})
}

//port:only-inputs
func PortRockstarSuggestedName(files []string, pattern string, fallbacks []string) (value, problem string) {
	return portIn(files, pattern, fallbacks, func(_ func(string) string, pattern string, fallbacks []string) (string, error) {
		return RockstarSuggestedName(pattern, fallbacks...)
	})
}

//port:only-inputs
func PortCachedJSONValue(files []string, pattern string, fallbacks []string, path, matchPath, matchValue string) (value, problem string) {
	return portIn(files, pattern, fallbacks, func(_ func(string) string, pattern string, fallbacks []string) (string, error) {
		return CachedJSONValue(pattern, fallbacks, path, matchPath, matchValue)
	})
}

// The next ones get the content of a cache as text.

func PortParseCachedJSONValue(data, path, matchPath, matchValue string) string {
	return parseCachedJSONValue([]byte(data), path, matchPath, matchValue)
}

func PortParseEAAvatarURLForUserIDs(data string, ids []string) string {
	return parseEAAvatarURLForUserIDs([]byte(data), ids)
}

func PortParseEAAvatarURLForUserID(data, id string) string {
	return parseEAAvatarURLForUserID([]byte(data), id)
}

func PortParseEANameForUserIDs(data string, ids []string) string {
	return parseEANameForUserIDs([]byte(data), ids)
}

func PortParseEANameForUserID(data, id string) string { return parseEANameForUserID([]byte(data), id) }

func PortParseGeForceNowPreferredUsername(data string) string {
	return parseGeForceNowPreferredUsername([]byte(data))
}

func PortGeforcePreferredUsernameFallback(data string) string {
	return geforcePreferredUsernameFallback([]byte(data))
}

func PortParseRockstarAvatarURL(data string) string { return parseRockstarAvatarURL([]byte(data)) }

func PortParseRockstarNickname(data string) string { return parseRockstarNickname([]byte(data)) }

//port:only-inputs
func PortRockstarField(data, tag string) []string {
	return append([]string{}, rockstarField([]byte(data), tag)...)
}

// The others are parts of the ones above and have no inputs.

//port:only-inputs
func PortFirstLargeURL(data string) string { return firstLargeURL([]byte(data)) }

//port:only-inputs
func PortParseEANameFromPlayerWindow(data string) string {
	return parseEANameFromPlayerWindow([]byte(data))
}

//port:only-inputs
func PortParseEAStringField(data, key string) string { return parseEAStringField([]byte(data), key) }

//port:only-inputs
func PortIsURLBoundary(c string) bool { return isURLBoundary(c[0]) }

//port:only-inputs
func PortCacheDataFiles(pattern string) ([]string, error) { return cacheDataFiles(pattern) }

//port:only-inputs
func PortSortByModDesc(paths []string) { sortByModDesc(paths) }

//port:only-inputs
func PortReadCacheFile(path string) string {
	data, _ := readCacheFile(path)
	return strings.ToValidUTF8(string(data), "")
}
