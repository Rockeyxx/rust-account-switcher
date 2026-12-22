package platform

import "os"

// PortEnvironment gives a function exactly these variables. On the Rust side, `Environment` in
// crates/core/tests/port_cases/environment.rs does the same. HOME and XDG_CONFIG_HOME count
// only on Linux.
func PortEnvironment(variables map[string]string) {
	for _, name := range []string{
		"HOME", "USERPROFILE", "AppData", "LocalAppData", "ProgramData", "ProgramFiles", "ProgramFiles(x86)",
		"XDG_CONFIG_HOME",
	} {
		_ = os.Setenv(name, variables[name])
	}
	// TcNo spells this one in two ways, which are the same only on Windows.
	_ = os.Setenv("APPDATA", variables["AppData"])
}
