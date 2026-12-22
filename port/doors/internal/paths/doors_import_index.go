package paths

func PortLoginCacheDir(root, platformKey string) (string, error) {
	ResetForTest(root)
	return LoginCacheDir(platformKey)
}

func PortAccountCacheDir(root, platformKey, accountName string) (string, error) {
	ResetForTest(root)
	return AccountCacheDir(platformKey, accountName)
}
