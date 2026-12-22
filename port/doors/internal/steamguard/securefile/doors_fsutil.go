package securefile

import "TcNo-Acc-Switcher/internal/portfiles"

//port:only-inputs
func PortIsReparsePoint(files map[string]string, path string) (link bool, cause string) {
	portfiles.In(files, []string{path}, func(paths []string) {
		var err error
		link, err = IsReparsePoint(paths[0])
		cause = portfiles.Cause(err)
	})
	return link, cause
}
