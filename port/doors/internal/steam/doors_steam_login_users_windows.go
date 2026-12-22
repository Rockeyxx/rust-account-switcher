package steam

import (
	"fmt"

	"TcNo-Acc-Switcher/internal/winutil"
)

const portRegistry = `HKCU\Software\Valve\Steam:`

func portClearAutoLogin() {
	for _, name := range []string{"AutoLoginUser", "RememberPassword"} {
		if err := winutil.RegistryWrite(portRegistry+name, ""); err != nil {
			panic(err)
		}
	}
}

// portAutoLogin returns AutoLoginUser and RememberPassword.
func portAutoLogin(string) []string {
	found := []string{"", ""}
	for i, name := range []string{"AutoLoginUser", "RememberPassword"} {
		if value, _, err := winutil.RegistryRead(portRegistry + name); err == nil {
			found[i] = fmt.Sprint(value)
		} else if !winutil.RegistryDeleteIsNotExist(err) {
			panic(err)
		}
	}
	return found
}
