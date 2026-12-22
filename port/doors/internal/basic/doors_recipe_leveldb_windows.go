package basic

// These two are not ported and have no inputs. Rust copies the database into memory.

//port:only-inputs
func PortLeveldbLockedDirROSnapshot(src string) (string, error) {
	return leveldbLockedDirROSnapshot(src)
}

//port:only-inputs
func PortCopyFileWideShare(src, dst string) error { return copyFileWideShare(src, dst) }
