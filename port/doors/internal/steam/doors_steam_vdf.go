package steam

// PortLoginUsersToText writes a whole loginusers.vdf. Each row is a list with the fields of
// LoginUser in the order of TcNo's file.
//
//port:only-inputs
func PortLoginUsersToText(rows [][]string) string {
	var users []LoginUser
	for _, r := range rows {
		users = append(users, LoginUser{
			SteamID64: r[0], AccountName: r[1], PersonaName: r[2], Timestamp: r[3], WantsOffline: r[4],
			MostRecent: r[5], AutoLogin: r[6], RememberPassword: r[7], SkipOfflineWarn: r[8],
		})
	}
	return string(KeyValueToText(LoginUsersToKeyValue(users)))
}
