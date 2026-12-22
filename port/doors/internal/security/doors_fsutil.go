package security

import "TcNo-Acc-Switcher/internal/portfiles"

//port:only-inputs
func PortWriteFileAtomicDurable(files map[string]string, path, text string) (after map[string]string, cause string) {
	after = portfiles.In(files, []string{path}, func(paths []string) {
		cause = portfiles.Cause(writeFileAtomicDurable(paths[0], []byte(text), 0o600))
	})
	return after, cause
}
