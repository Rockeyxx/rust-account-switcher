package paths

// rust-anything calls only public functions.

func PortWindowsReservedFileStem(s string) bool { return windowsReservedFileStem(s) }
