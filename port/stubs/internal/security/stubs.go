package security

import (
	"os"
	"path/filepath"
)

// PortEncrypted says whether TcNo's saved logins are encrypted. A door may set it.
var PortEncrypted bool

func SavedAccountDataEncrypted() bool { return PortEncrypted }

func RequireUnlocked() error { return nil }

func AccountRestoreDir(_, _, _, normalDir string) (string, func(), error) {
	return normalDir, func() {}, nil
}

func BeginAccountSave(platformKey, uniqueID, accountName, normalDir string) (AccountSave, error) {
	parent := filepath.Dir(normalDir)
	if err := os.MkdirAll(parent, 0o755); err != nil {
		return AccountSave{}, err
	}
	folder, err := os.MkdirTemp(parent, ".account-save-")
	return AccountSave{
		PlatformKey: platformKey,
		UniqueID:    uniqueID,
		AccountName: accountName,
		DestRoot:    folder,
	}, err
}

func CommitAccountSave(save AccountSave, normalDir string) error {
	if err := os.RemoveAll(normalDir); err != nil {
		return err
	}
	return os.Rename(save.DestRoot, normalDir)
}

func CleanupAccountSave(AccountSave) {}

func RemoveAccountCache(string, string, string, string) error { return nil }
