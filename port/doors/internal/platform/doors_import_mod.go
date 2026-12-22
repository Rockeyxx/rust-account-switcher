package platform

//port:only-inputs
func PortResolveUserDataDir(files []string, variables map[string]string, exeDir, userDataPath string) (string, bool) {
	folder := NewPortFiles(files)
	defer folder.Remove()
	PortEnvironment(folder.InAll(variables))
	path, err := ResolveUserDataDir(folder.In(exeDir), AppSettings{UserDataPath: folder.In(userDataPath)})
	return folder.Out(path), err == nil
}
