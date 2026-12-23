package platforms

// PortParseRiotLockfile returns the port and the password. RASwitcher speaks only https with the
// client, so there are no inputs with http.
//
//port:only-inputs
func PortParseRiotLockfile(data string) (int, string, string) {
	lock, err := ParseRiotLockfile(data)
	if err != nil {
		return 0, "", err.Error()
	}
	return lock.Port, lock.Password, ""
}
