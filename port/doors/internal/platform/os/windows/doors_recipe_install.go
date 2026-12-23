package windows

// PortResolveLnkTarget has no inputs, because PortProgramOfShortcut compares it.
//
//port:only-inputs
func PortResolveLnkTarget(path string) (string, error) { return ResolveLnkTarget(path) }

// PortFindExeViaShortcuts has no inputs, because PortProgramOfShortcut compares it.
//
//port:only-inputs
func PortFindExeViaShortcuts(titles, program string) (string, bool) {
	return FindExeViaShortcuts(titles, program)
}
