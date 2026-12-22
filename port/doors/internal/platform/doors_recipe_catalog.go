package platform

import (
	"bytes"
	"encoding/json"
	"sort"
	"strings"
)

// An empty text stands for the real Platforms.json, so that the recording does not repeat it.
func portCatalog(raw string) []byte {
	if raw == "" {
		return portPlatforms
	}
	return []byte(raw)
}

// The words of Go's JSON library are not TcNo's.
func portCatalogError(err error) string {
	if strings.HasPrefix(err.Error(), "unknown platform: ") || strings.Contains(err.Error(), "missing Platforms") {
		return err.Error()
	}
	return "invalid"
}

func portList(list []string) []string { return append([]string{}, list...) }

func portJSON(value any) string {
	var out bytes.Buffer
	encoder := json.NewEncoder(&out)
	encoder.SetEscapeHTML(false)
	port(encoder.Encode(value))
	return strings.TrimSpace(out.String())
}

//port:only-inputs
func PortParsePlatformNames(raw string) (names []string, problem string) {
	names, err := parsePlatformNames(portCatalog(raw))
	if err != nil {
		return nil, strings.TrimPrefix(portCatalogError(err), "invalid Platforms.json: ")
	}
	return portList(names), ""
}

// PortParseDescriptor returns what RASwitcher uses of a recipe, as JSON with sorted keys. The order
// of PathListToClear is random in Go, so it is sorted.
//
//port:only-inputs
func PortParseDescriptor(raw, platformKey string) (recipe, problem string) {
	d, err := ParseDescriptor(portCatalog(raw), platformKey)
	if err != nil {
		return "", portCatalogError(err)
	}
	sort.Strings(d.PathListToClear)
	var session any
	if s := d.Extras.CredentialSession; s != nil {
		session = map[string]any{
			"Target": s.Target, "FallbackTokenSelector": s.FallbackTokenSelector,
			"SnapshotFile": s.SnapshotFile, "JSONFiles": portList(s.JSONFiles),
		}
	}
	variables := d.Extras.Variables
	if variables == nil {
		variables = map[string]string{}
	}
	return portJSON(map[string]any{
		"ExeLocationDefault":       portList(d.ExeLocationDefault),
		"ExeExtraArgs":             d.ExeExtraArgs,
		"GetPathFromShortcutNamed": d.GetPathFromShortcutNamed,
		"ExesToEnd":                portList(d.ExesToEnd),
		"PathListToClear":          portList(d.PathListToClear),
		"AddNewFilesToClear":       portList(d.AddNewFilesToClear),
		"SwitchFilesToClear":       portList(d.SwitchFilesToClear),
		"LoginFiles":               d.LoginFiles,
		"AllFilesRequired":         d.AllFilesRequired,
		"RequiredLoginFiles":       portList(d.RequiredLoginFiles),
		"DisabledByDefault":        d.DisabledByDefault,
		"ExitBeforeInteract":       d.ExitBeforeInteract,
		"ExitBeforeSave":           d.ExitBeforeSave,
		"RegDeleteOnClear":         d.RegDeleteOnClear,
		"UniqueIdFile":             d.UniqueIdFile,
		"UniqueIdMethod":           d.UniqueIdMethod,
		"UniqueIdRegex":            d.UniqueIdRegex,
		"Extras": map[string]any{
			"ConfigOverrides":                  append([]ConfigOverride{}, d.Extras.ConfigOverrides...),
			"CredentialSession":                session,
			"CachePaths":                       portList(d.Extras.CachePaths),
			"variables":                        variables,
			"ProfilePicPath":                   d.Extras.ProfilePicPath,
			"ProfilePicFromFile":               d.Extras.ProfilePicFromFile,
			"ProfilePicRegex":                  d.Extras.ProfilePicRegex,
			"BuiltInUsernameFile":              d.Extras.BuiltInUsernameFile,
			"BuiltInUsernameFileFallbacks":     portList(d.Extras.BuiltInUsernameFileFallbacks),
			"BuiltInUsernameJSONPath":          d.Extras.BuiltInUsernameJSONPath,
			"BuiltInUsernameJSONMatchPath":     d.Extras.BuiltInUsernameJSONMatchPath,
			"BuiltInProfileImageFile":          d.Extras.BuiltInProfileImageFile,
			"BuiltInProfileImageFileFallbacks": portList(d.Extras.BuiltInProfileImageFileFallbacks),
			"BuiltInUserId":                    d.Extras.BuiltInUserId,
			"ClosingMethod":                    d.Extras.ClosingMethod,
			"ForceClosingMethod":               d.Extras.ForceClosingMethod,
			"QuitArgs":                         d.Extras.QuitArgs,
		},
	}), ""
}

func portEntry(e PlatformEntry) string {
	return portJSON([]any{portList(e.ExeLocationDefault), e.GetPathFromShortcutNamed, portList(e.ExesToEnd)})
}

//port:only-inputs
func PortParsePlatformEntry(raw, platformKey string) (entry, problem string) {
	e, err := parsePlatformEntry(portCatalog(raw), platformKey)
	if err != nil {
		return "", portCatalogError(err)
	}
	return portEntry(e), ""
}

//port:only-inputs
func PortToPlatformEntry(raw, platformKey string) (entry, problem string) {
	d, err := ParseDescriptor(portCatalog(raw), platformKey)
	if err != nil {
		return "", portCatalogError(err)
	}
	return portEntry(d.ToPlatformEntry()), ""
}

// PortUnmarshalJSON reads what a recipe has as ExeLocationDefault.
//
//port:only-inputs
func PortUnmarshalJSON(data string) (paths []string, problem string) {
	var list ExeLocationDefaultList
	if err := list.UnmarshalJSON([]byte(data)); err != nil {
		return nil, "invalid"
	}
	return portList(list), ""
}

//port:only-inputs
func PortPrimaryExeName(variables map[string]string, paths []string) string {
	PortEnvironment(variables)
	return primaryExeName(PlatformEntry{ExeLocationDefault: paths})
}

//port:only-inputs
func PortFirstExpanded(variables map[string]string, paths []string) string {
	PortEnvironment(variables)
	return ExeLocationDefaultList(paths).FirstExpanded()
}

//port:only-inputs
func PortFirstExistingExe(files []string, variables map[string]string, paths []string) string {
	folder := NewPortFiles(files)
	defer folder.Remove()
	PortEnvironment(folder.InAll(variables))
	list := ExeLocationDefaultList{}
	for _, path := range paths {
		list = append(list, folder.In(path))
	}
	return folder.Out(list.FirstExistingExe())
}
