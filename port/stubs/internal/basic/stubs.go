package basic

import (
	"log/slog"
	"os"
	"path/filepath"

	"TcNo-Acc-Switcher/internal/platform"
)

// PortLoginFolder holds the saved logins. A door may set it.
var PortLoginFolder = filepath.Join(os.TempDir(), "LoginCache")

func accountCacheDir(platformKey, accountName string) (string, error) {
	return filepath.Join(PortLoginFolder, platformKey, accountName), nil
}

func (b *BasicService) deps() FlowDeps { return FlowDeps{PS: &platform.PlatformService{}} }

// readValue reads from a copy, like the Rust version.
func (s *levelDBStore) readValue(dbPath, key, jsonPath string) (string, error) {
	folder, err := leveldbLockedDirROSnapshot(dbPath)
	if err != nil {
		// TcNo has no such copy for Linux.
		if folder, err = os.MkdirTemp("", "leveldb-"); err != nil {
			return "", err
		}
		if err := os.CopyFS(folder, os.DirFS(dbPath)); err != nil {
			return "", err
		}
	}
	defer os.RemoveAll(folder)
	db, err := openReadOnlyLevelDB(folder)
	if err != nil {
		return "", err
	}
	defer db.Close()
	return readLevelDBValue(dbPath, db, key, jsonPath)
}

func descriptorVarsLog() *slog.Logger { return slog.New(slog.DiscardHandler) }

func logFlow() *slog.Logger { return slog.New(slog.DiscardHandler) }

func profileImageProviderLog() *slog.Logger { return slog.New(slog.DiscardHandler) }

func ForgetAccountTagAssignments(string, string) error { return nil }

func closeSharedLevelDBHandles(string) {}

func emitUpdatingFileStatus(string) {}

func finishActionBarStatus(*error) {}

func logLoginFilesOrder(string, FlowContext) {}

func logUniqueIDResult(string, string, string, error) {}

func migrateLegacyAccountLayouts(string) {}

func normalizeTagMaps(*idsFile) {}

func pruneCredentialSessionRecovery(credentialSessionConfig) error { return nil }

func pruneUnusedTagDefinitions(*idsFile) {}

func queueAutomatedProfileImage(string, string, string, platform.Descriptor, string) error {
	return nil
}

// PortPicture is the last picture that TcNo wanted to load or copy.
var PortPicture string

func queueProfileImageDownload(_, _, address string, _ int) { PortPicture = address }

func queueProfileImageLocalCache(_, _, file string) { PortPicture = file }

func recordBasicTrayRecent(string, string) {}

func saveCredentialSessionRecovery(credentialSessionConfig, *credentialSessionRecovery) (string, error) {
	return "", nil
}

func syncBasicTrayKnownAccountsFor(string, map[string]string) {}

func touchLastUsed(string, string) error { return nil }

func validateAccountSaveName(map[string]string, string, string) error { return nil }

func writeIDs(string, map[string]string) error { return nil }

func writeIdsFile(string, idsFile) error { return nil }
