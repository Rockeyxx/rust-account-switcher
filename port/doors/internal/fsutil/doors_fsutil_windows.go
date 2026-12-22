package fsutil

import "syscall"

//port:only-inputs
func PortIsRetriableRenameErr(number uint32) bool {
	return isRetriableRenameErr(syscall.Errno(number))
}
