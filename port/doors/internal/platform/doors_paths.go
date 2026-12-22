package platform

//port:only-inputs
func PortUserHomeDir(variables map[string]string) string {
	PortEnvironment(variables)
	return userHomeDir()
}

//port:only-inputs
func PortPathTokens(variables map[string]string) map[string]string {
	PortEnvironment(variables)
	tokens := map[string]string{}
	for _, token := range pathTokens() {
		tokens[token.name] = token.value
	}
	return tokens
}

func PortExpandWindowsPath(variables map[string]string, s string) string {
	PortEnvironment(variables)
	return ExpandWindowsPath(s)
}

func PortExpandPathTokens(variables map[string]string, s, platformFolder, uniqueID, fileName, largestPath string) string {
	PortEnvironment(variables)
	return ExpandPathTokens(s, PathTokenContext{
		PlatformFolder: platformFolder,
		UniqueID:       uniqueID,
		FileName:       fileName,
		LargestPath:    largestPath,
	})
}

// PortExpandRegex returns what the expression finds in the text. All expressions come from
// Platforms.json, so generated ones would only compare the two libraries.
//
//port:only-inputs
func PortExpandRegex(nameOrPattern, text string) (groups []string, state string) {
	re, err := ExpandRegex(nameOrPattern)
	switch {
	case err != nil:
		return nil, "invalid"
	case re == nil:
		return nil, "none"
	}
	return re.FindStringSubmatch(text), "found"
}
