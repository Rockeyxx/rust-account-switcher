package paths

// PortDataRoot has no inputs. TcNo remembers its folder there, and RASwitcher passes it on instead.
//
//port:only-inputs
func PortDataRoot(root string) (string, error) {
	ResetForTest(root)
	return DataRoot()
}
