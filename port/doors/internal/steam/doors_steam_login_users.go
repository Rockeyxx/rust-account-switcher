package steam

import (
	"errors"
	"strings"
	"syscall"

	"TcNo-Acc-Switcher/internal/portfiles"
	"TcNo-Acc-Switcher/internal/steam/accountstore"
	"TcNo-Acc-Switcher/internal/vdfsafe"
)

// TcNo finds registry.vdf next to this folder on Linux.
const portSteamFolder = ".local/share/Steam"

// portConfig calls the function with a Steam folder that has these files in its folder config, and
// returns what is in there afterwards.
func portConfig(files map[string]string, call func(root string)) map[string]string {
	const config = portSteamFolder + "/config/"
	all := map[string]string{config: ""}
	for name, text := range files {
		all[config+name] = text
	}
	found := map[string]string{}
	for name, text := range portfiles.In(all, []string{portSteamFolder}, func(paths []string) { call(paths[0]) }) {
		if name, inside := strings.CutPrefix(name, config); inside && name != "" {
			found[name] = text
		}
	}
	return found
}

// portRows turns accounts into lists with the fields of LoginUser in the order of TcNo's file.
func portRows(users []LoginUser) [][]string {
	rows := [][]string{}
	for _, u := range users {
		rows = append(rows, []string{
			u.SteamID64, u.AccountName, u.PersonaName, u.Timestamp, u.WantsOffline, u.MostRecent, u.AutoLogin,
			u.RememberPassword, u.SkipOfflineWarn,
		})
	}
	return rows
}

// portRowsOf reads the text of an account list without its backup. It returns nothing if the text is
// damaged.
func portRowsOf(text string) (rows [][]string) {
	portConfig(map[string]string{"loginusers.vdf": text}, func(root string) {
		if users, err := ParseLoginUsers(LoginUsersPath(root)); err == nil {
			rows = portRows(users)
		}
	})
	return rows
}

// portProblem names the cause of a system error. Another one means that the file is damaged.
func portProblem(err error) string {
	var number syscall.Errno
	if err == nil || errors.As(err, &number) {
		return portfiles.Cause(err)
	}
	return "damaged"
}

// portSaved sets the accounts that TcNo itself keeps. Each one is an ID, a login name and a name.
func portSaved(accounts [][]string) {
	accountstore.PortRecords = nil
	for _, a := range accounts {
		accountstore.PortRecords = append(accountstore.PortRecords,
			accountstore.Record{SteamID64: a[0], AccountName: a[1], PersonaName: a[2]})
	}
}

//port:only-inputs
func PortParseLoginUsers(files map[string]string) (rows [][]string, problem string) {
	portConfig(files, func(root string) {
		users, err := ParseLoginUsers(LoginUsersPath(root))
		rows, problem = portRows(users), portProblem(err)
	})
	return rows, problem
}

// PortActiveSessionSteamID64 gets an account list as text.
//
//port:only-inputs
func PortActiveSessionSteamID64(text string) (active string) {
	portConfig(map[string]string{"loginusers.vdf": text}, func(root string) {
		users, _ := ParseLoginUsers(LoginUsersPath(root))
		active = ActiveSessionSteamID64(users)
	})
	return active
}

// PortHasLoginUser gets an account list as text.
//
//port:only-inputs
func PortHasLoginUser(text, id string) (has bool) {
	portConfig(map[string]string{"loginusers.vdf": text}, func(root string) {
		users, _ := ParseLoginUsers(LoginUsersPath(root))
		has = hasLoginUser(users, id)
	})
	return has
}

// PortChildStringCI looks for a key in the outer section of a text.
//
//port:only-inputs
func PortChildStringCI(text, key string) string {
	kv, err := vdfsafe.ReadBytes([]byte(text))
	if err != nil {
		panic(err)
	}
	return childStringCI(kv, key)
}

//port:only-inputs
func PortLoginUsersFileExists(files map[string]string) (exists bool) {
	portConfig(files, func(root string) { exists = LoginUsersFileExists(root) })
	return exists
}

// PortKnownAccountAsLoginUser returns the row for an account that TcNo has saved.
//
//port:only-inputs
func PortKnownAccountAsLoginUser(saved [][]string, id string) [][]string {
	portSaved(saved)
	user, known := knownAccountAsLoginUser(id)
	if !known {
		return nil
	}
	return portRows([]LoginUser{user})
}

//port:only-inputs
func PortPreflightSwitchTarget(files map[string]string, saved [][]string, id string) (problem string) {
	portSaved(saved)
	portConfig(files, func(root string) {
		if err := preflightSwitchTarget(root, id); errors.Is(err, ErrSwitchTargetHasNoLoginName) {
			problem = "no login name"
		} else if err != nil {
			problem = "unknown"
		}
	})
	return problem
}

// PortWriteLoginUsersAndAutoLogin returns the new account list, its backup, and the two values that
// TcNo writes into the registry.
//
//port:only-inputs
func PortWriteLoginUsersAndAutoLogin(files map[string]string, saved [][]string, id string) (
	rows [][]string, backup string, registry []string, problem string,
) {
	portSaved(saved)
	after := portConfig(files, func(root string) {
		portClearAutoLogin()
		err := writeLoginUsersAndAutoLogin(root, id, false)
		problem = portProblem(err)
		if err != nil && strings.Contains(err.Error(), "is unknown to Steam") {
			problem = "unknown"
		}
		registry = portAutoLogin(root)
	})
	if problem == "" {
		rows = portRowsOf(after["loginusers.vdf"])
	}
	return rows, after["loginusers.vdf_last"], registry, problem
}

//port:only-inputs
func PortRemoveSteamAccountFromVDF(files map[string]string, id string) (rows [][]string, backup, problem string) {
	after := portConfig(files, func(root string) { problem = portProblem(RemoveSteamAccountFromVDF(root, id)) })
	if problem == "" {
		rows = portRowsOf(after["loginusers.vdf"])
	}
	return rows, after["loginusers.vdf_last"], problem
}

// PortSetShowSteamSwitcher returns config.vdf afterwards.
//
//port:only-inputs
func PortSetShowSteamSwitcher(files map[string]string, show bool) (text, problem string) {
	after := portConfig(files, func(root string) { problem = portProblem(setShowSteamSwitcher(root, show)) })
	return after["config.vdf"], problem
}
