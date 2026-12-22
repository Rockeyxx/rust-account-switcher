package platform

import "slices"

// PortResolveSafeDeletePattern looks at the disk, because the folder of each placeholder has to
// exist.
//
//port:only-inputs
func PortResolveSafeDeletePattern(files []string, variables map[string]string, raw, platformFolder, uniqueID string) (string, error) {
	folder := NewPortFiles(files)
	defer folder.Remove()
	PortEnvironment(folder.InAll(variables))
	path, err := ResolveSafeDeletePattern(folder.In(raw), PathTokenContext{
		PlatformFolder: folder.In(platformFolder),
		UniqueID:       uniqueID,
	})
	return folder.Out(path), folder.outError(err)
}

//port:only-inputs
func PortCachePlaceholderBases(files []string, variables map[string]string, raw, platformFolder string) ([]string, error) {
	folder := NewPortFiles(files)
	defer folder.Remove()
	PortEnvironment(folder.InAll(variables))
	bases, err := cachePlaceholderBases(raw, PathTokenContext{PlatformFolder: folder.In(platformFolder)})
	for i, base := range bases {
		bases[i] = folder.Out(base)
	}
	slices.Sort(bases)
	return bases, folder.outError(err)
}

//port:only-inputs
func PortExpandDeletePatternMatches(files []string, path string) []string {
	folder := NewPortFiles(files)
	defer folder.Remove()
	found := []string{}
	for _, match := range ExpandDeletePatternMatches(folder.In(path)) {
		found = append(found, folder.Out(match))
	}
	return found
}

type portError string

func (e portError) Error() string { return string(e) }

func (f PortFiles) outError(err error) error {
	if err == nil {
		return nil
	}
	return portError(f.Out(err.Error()))
}

//port:only-inputs
func PortValidateDeleteTargetPath(path string) error { return ValidateDeleteTargetPath(path) }
