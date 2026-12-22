package steam

import "strings"

// portClearAutoLogin has nothing to do, because each call has a registry.vdf of its own.
func portClearAutoLogin() {}

// portAutoLogin returns AutoLoginUser and RememberPassword.
func portAutoLogin(root string) []string {
	node, err := readRegistryVDF(registryVDFPath(root))
	if err != nil {
		panic(err)
	}
	for _, name := range autoLoginKeyPath {
		node = *childByNameCI(&node, name)
	}
	found := []string{"", ""}
	for _, value := range node.Children {
		for i, name := range []string{"AutoLoginUser", "RememberPassword"} {
			if strings.EqualFold(value.Key, name) {
				found[i] = value.Value
			}
		}
	}
	return found
}
