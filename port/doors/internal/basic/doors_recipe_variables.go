package basic

import "TcNo-Acc-Switcher/internal/platform"

// PortRecipe is what a recipe says about its values.
type PortRecipe struct {
	Variables  map[string]string
	LoginFiles map[string]string
	UserID     string
	Launcher   string // The folder of the launcher
	UniqueID   string
	Account    string // The folder of the saved account. Empty for the launcher's own files
}

type portReader struct {
	folder     platform.PortFiles
	descriptor platform.Descriptor
	launcher   string
	ctx        platform.PathTokenContext
	account    string
}

func newPortReader(files []string, variables map[string]string, recipe PortRecipe) portReader {
	folder := platform.NewPortFiles(files)
	platform.PortEnvironment(folder.InAll(variables))
	reader := portReader{folder: folder, launcher: folder.In(recipe.Launcher), account: folder.In(recipe.Account)}
	reader.ctx.UniqueID = recipe.UniqueID
	// resolveLevelDBReference looks for the folder here.
	reader.ctx.PlatformFolder = reader.launcher
	reader.descriptor.LoginFiles = map[string]string{}
	for live, saved := range recipe.LoginFiles {
		reader.descriptor.LoginFiles[folder.In(live)] = saved
	}
	reader.descriptor.Extras.Variables = folder.InAll(recipe.Variables)
	reader.descriptor.Extras.BuiltInUserId = folder.In(recipe.UserID)
	return reader
}

func (r portReader) close() {
	closeSharedLevelDBHandles("test")
	r.folder.Remove()
}

func (r portReader) out(values map[string]string) map[string]string {
	for name, value := range values {
		values[name] = r.folder.Out(value)
	}
	return values
}

//port:only-inputs
func PortResolveDescriptorVariables(files []string, variables map[string]string, recipe PortRecipe) map[string]string {
	r := newPortReader(files, variables, recipe)
	defer r.close()
	return r.out(resolveDescriptorVariables(r.descriptor, r.launcher, r.ctx, r.account, r.account != ""))
}

//port:only-inputs
func PortResolveDescriptorValue(files []string, variables map[string]string, recipe PortRecipe, raw string, known map[string]string) string {
	r := newPortReader(files, variables, recipe)
	defer r.close()
	return r.folder.Out(resolveDescriptorValue(r.descriptor, r.folder.In(raw), r.launcher, r.ctx, known, r.account, r.account != ""))
}

// PortResolveBuiltInRuntimeVariables also compares resolveBuiltInUserID.
//
//port:only-inputs
func PortResolveBuiltInRuntimeVariables(files []string, variables map[string]string, recipe PortRecipe, launcher string, known map[string]string) map[string]string {
	r := newPortReader(files, variables, recipe)
	defer r.close()
	return r.out(resolveBuiltInRuntimeVariables(launcher, r.descriptor, r.launcher, r.ctx, known, r.account, r.account != ""))
}

//port:only-inputs
func PortResolveLatestModifiedFileValue(files []string, variables map[string]string, value string) (path string, handled bool, problem string) {
	r := newPortReader(files, variables, PortRecipe{})
	defer r.close()
	path, handled, err := resolveLatestModifiedFileValue(r.folder.In(value), "", r.ctx)
	return r.folder.Out(path), handled, portProblem(err)
}

//port:only-inputs
func PortResolveSQLiteValue(files []string, variables map[string]string, value string) (text string, handled bool, problem string) {
	r := newPortReader(files, variables, PortRecipe{})
	defer r.close()
	text, handled, err := resolveSQLiteValue(r.folder.In(value), "", r.ctx)
	if problem = portProblem(err); problem == "query SQLITE db" {
		problem = "sqlite"
	}
	return text, handled, problem
}

//port:only-inputs
func PortMapLivePathToSavedPath(variables map[string]string, recipe PortRecipe, live string) string {
	r := newPortReader(nil, variables, recipe)
	defer r.close()
	return r.folder.Out(mapLivePathToSavedPath(r.descriptor, r.launcher, r.ctx, r.folder.In(live), r.account))
}

func PortNonGlobPrefix(path string) string { return nonGlobPrefix(path) }

func PortParseBattleNetAccountIDFromLogData(data string) string {
	return parseBattleNetAccountIDFromLogData([]byte(data))
}

//port:only-inputs
func PortExpandDescriptorVariables(s string, known map[string]string) string {
	return expandDescriptorVariables(s, known)
}

//port:only-inputs
func PortExpandWithDescriptorVariables(variables map[string]string, s string, known map[string]string, launcher string) string {
	platform.PortEnvironment(variables)
	return expandWithDescriptorVariables(s, known, launcher, platform.PathTokenContext{})
}

// PortMapSavedLevelDBReference has no inputs, because the values of saved accounts compare it.
//
//port:only-inputs
func PortMapSavedLevelDBReference(ref string) string {
	return mapSavedLevelDBReference(platform.Descriptor{}, "", platform.PathTokenContext{}, ref, "")
}
