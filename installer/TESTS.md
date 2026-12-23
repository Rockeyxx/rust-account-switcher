# Final tests on a Windows PC

These tests are done once, with the finished version. `test.cmd` leads you through them and writes the results into `RASwitcher-test-results.txt`. You do not have to read this list first. It has the same steps, numbers and words as the script.

## Start

1. Download `RASwitcher-test` from the run of the workflow Programs on GitHub.
2. Right-click the zip, choose Properties, tick "Unblock" and press OK. Without this, Windows asks about each program.
3. Unpack the whole zip into a folder of its own.
4. Double-click `test.cmd`. It needs no administrator rights and installs nothing except RASwitcher.

Part 1 is the important one. It takes about 40 minutes of work, and 5 more minutes in which nobody touches the PC. This counts two launchers besides Steam, and each further one takes 4 minutes. The script shows at the beginning what to have ready.

You can stop after each step. The next start of `test.cmd` goes on there. To do steps once more, open a terminal in the folder and type, for example, `.\test.cmd -Repeat 5,12`.

At the end, send `RASwitcher-test-results.txt`. It has no account names, mail addresses or folders in it, except if you type one yourself.

## What the script does with your PC

- It reads the log of RASwitcher and looks whether a program or an entry of RASwitcher is there. For the import it compares the sizes and times of TcNo's files. It opens no file or registry value that contains a login.
- It asks before each step. Every step that could end in a new sign-in says so with the same words.
- It sends no keys and no mouse clicks, and it never ends a launcher. In the crash steps it ends the copy of RASwitcher that it has started itself.
- In part 1 it uninstalls RASwitcher once and installs it again. It starts the uninstaller so that it asks nothing and always keeps the saved accounts.
- It keeps two files next to itself: the results and `RASwitcher-test-notes.json`. If it cannot read its notes, it keeps them as `RASwitcher-test-notes.json.damaged` and begins again.
- It changes no setting of RASwitcher. The warning before a login ends is off in a new installation, so the script asks you to turn it on for some steps and to turn it off again.
- Variables for tests are given only to the copy of RASwitcher that the script starts. When the script ends, it opens RASwitcher again without them.
- Part 1 begins with a test version that has a lower number. The update step replaces it with the version for users. If that fails or you stop earlier, the script offers the normal installer.

If something was not clear, such as a missing line in the log, the result is "not checked" with the reason. It never counts as passed.

## What the script cannot see

- Which account a launcher shows in its own window. It asks you.
- Whether an account was removed or imported, because the log has no line for that. It asks you too.
- Whether Steam has really renewed a login, if that login had 60 days or more. This needs a login with fewer days.
- The size of a saved login, because the script does not look into the folder with the logins.
- An update that is older, is signed for another file, or is signed with the spare key. `crates/app/tests/update.rs` tests these.

## Part 1. Must: what could lose a login or make the app useless

### 1. Install the test version

About 2 min, check 8.

- The script starts the installer of a test version with a lower number. A later step updates it to the version for users.
- Click through the installer. Take away the tick at "Open RASwitcher" on its last page.
- [ ] Did the installer work without the question of Windows for administrator rights?

### 2. First start

About 1 min, check 3 and 10.

- The script opens RASwitcher and measures how long that takes. The limit is 2 seconds.
- Then it shows which launchers it has found itself.
- Do not press a button "Update to ..." yet. That comes in a later step.
- With the settings of a new installation there is no daily task yet. The script checks that.
- [ ] Are all these launchers in RASwitcher, on the left or on the page "Add launcher"?
- [ ] Does RASwitcher show the right signed-in account for each launcher that you know?

### 3. Steam: switch to the other account and back

About 3 min, check 1 and 10.

- Choose Steam in RASwitcher and switch to another account.
- Wait until Steam is open, and then switch back to the first account.
- [ ] Did Steam open with the right account both times, without a password?

### 4. Steam: add an account and cancel it

About 1 min, check 1.

- Press "Add account" for Steam. When Steam shows its sign-in window, press "Cancel" in RASwitcher.
- [ ] Is Steam open again with the account from before, without a password?

### 5. Steam: the warning, and a renewal from its button

About 5 min, check 4.

- The warning is off at first. The script asks you to turn it on in Settings, and at the end to turn it off again.
- The script asks for the smallest number of days in the column "Login lasts".
- Then it lets the daily check of the app believe that the login ends soon. Only this one start of the app gets the changed days.
- Windows shows a notification. Press its button "Renew now" (or "Renew both", "Renew all").
- Steam opens for about 30 seconds as each account and then goes back.
- [ ] Is Steam signed in to the account from before?

### 6. A launcher with its login in files

About 4 min, check 3.

- Choose the launcher in RASwitcher, press "Add account" and sign in with your second account. If two accounts are there already, leave this out.
- Switch to the first account, then to the second one, and then to the first one again.
- [ ] Did the launcher open with the right account each time, without a password?

### 7. A launcher with its login in the registry

About 4 min, check 3.

- Choose the launcher in RASwitcher, press "Add account" and sign in with your second account. If two accounts are there already, leave this out.
- Switch to the first account, then to the second one, and then to the first one again.
- [ ] Did the launcher open with the right account each time, without a password?

### 8. A launcher with its login in Windows' credentials

About 4 min, check 3.

- Choose the launcher in RASwitcher, press "Add account" and sign in with your second account. If two accounts are there already, leave this out.
- Switch to the first account, then to the second one, and then to the first one again.
- [ ] Did the launcher open with the right account each time, without a password?

### 9. A launcher with its login as an app from the Microsoft Store

About 4 min, check 3.

- Choose the launcher in RASwitcher, press "Add account" and sign in with your second account. If two accounts are there already, leave this out.
- Switch to the first account, then to the second one, and then to the first one again.
- [ ] Did the launcher open with the right account each time, without a password?

### 10. RASwitcher is ended in the middle of a switch

About 2 min, check 2.

- The script takes a launcher from an earlier step and starts RASwitcher so that it waits in the middle of a switch.
- Switch to the other account. The script ends RASwitcher at the worst moment and starts it again.
- RASwitcher then has to put the account from before back by itself. The launcher stays closed.
- [ ] Did RASwitcher say that the last switch was interrupted, and that you are signed in to the account from before?
- [ ] Open the launcher yourself. Is the account from before signed in, without a password?

### 11. Remove an account

About 1 min, check 3.

- Choose an account that is not signed in and that may be signed out. If you have none, skip this step.
- Press "Change", then "Remove account", and read the question. Press "Remove".
- [ ] Did the question say what happens to this login?
- [ ] Is the account gone from the list, and are all other accounts still there?

### 12. Xbox app: switch there and back

About 3 min, check 5 and 3.

- Note which account the Xbox app has now, and which one the Microsoft Store has. Leave the Microsoft Store closed.
- Choose Xbox app in RASwitcher, press "Add account" and add your second Microsoft account.
- Switch to the first account, then to the second one, and then to the first one again.
- If Windows asks for administrator rights, press Yes.
- [ ] Did the Xbox app show the right account each time, without a password?
- [ ] Does the Microsoft Store still have the same account as before, also after you open it once more?

### 13. Microsoft Store: switch there and back

About 3 min, check 5 and 3.

- Note which account the Microsoft Store has now, and which one the Xbox app has. Open the Xbox app first, and leave it open.
- Choose Microsoft Store in RASwitcher, press "Add account" and add your second Microsoft account.
- Switch to the first account, then to the second one, and then to the first one again.
- If Windows asks for administrator rights, press Yes.
- [ ] Did the Microsoft Store show the right account each time, without a password?
- [ ] Does the Xbox app still have the same account as before, also after you open it once more?

### 14. Import an account from TcNo

About 3 min, check 6.

- Close TcNo Account Switcher. The script notes the sizes and times of the files in its folder. It does not open them.
- In RASwitcher, open Settings and press "Import". Choose one account or more and press "Import 1 account".
- Switch to an imported account, and then back.
- [ ] Did the launcher open with the imported account, without a new sign-in?

### 15. Update from a server on this PC

About 3 min, check 7.

- The script is the server. First it hands out a damaged file, which RASwitcher has to refuse.
- Then it hands out the right file. RASwitcher installs it, closes and opens again by itself.
- [ ] Does RASwitcher say that it now has the new version?
- [ ] Are all your accounts still in RASwitcher?

### 16. Uninstall, keep the accounts, and install again

About 3 min, check 8.

- With Steam on this PC, the script first asks you to turn on the warning in Settings. Then there is a daily task that has to go.
- The script starts the uninstaller in a way that asks nothing and always keeps your saved accounts.
- Then the script looks for leftovers and starts the installer of the version for users.
- [ ] Are all your accounts in RASwitcher again?

### 17. RAM and CPU time of the open window

About 6 min, check 10.

- The script opens RASwitcher, and a second window with 30 made-up accounts. For 5 minutes nobody touches the PC. A minute in which somebody does is not counted.
- The limits are 30 MB of RAM and 0.1 seconds of CPU time.

### 18. Is everything signed in as before?

About 1 min, check 3.

- The script asks for each launcher of this part whether the account from before the tests is signed in again.
- If not, switch to it in RASwitcher now, or sign in once.

## Part 2. Should: the other launchers, notifications, and how it looks

### 19. Steam: ten switches in a row

About 5 min, check 1 and 10.

- Switch between two Steam accounts ten times. Wait each time until Steam is open.
- [ ] Did Steam open with the right account every time, without a password?

### 20. Steam: a switch while a game runs

About 3 min, check 1.

- Start a small Steam game without anti-cheat and without anything unsaved. Then try to switch in RASwitcher.
- RASwitcher says "A game is running". Press "Cancel": nothing may change. Switch once more and press "Switch anyway".
- Afterwards switch back to the first account.
- [ ] Did nothing change after "Cancel"?
- [ ] Did "Switch anyway" close the game and switch the account?

### 21. Steam runs as administrator

About 4 min, check 1.

- Close Steam. Right-click its shortcut and choose "Run as administrator".
- Try to switch, press "Restart as administrator", and answer No to the question of Windows. Nothing may change.
- Do the same again and answer Yes. Then switch back to the first account.
- [ ] Did nothing change after No?
- [ ] After Yes, did the switch work, and is a normal copy of RASwitcher with its icon there again?
- [ ] Task Manager, Details, column "Elevated": is it "No" for steam.exe and for raswitcher.exe?

### 22. Steam and others with only an icon close by themselves

About 2 min, check 1.

- Close the window of Steam, so that only its icon next to the clock is left. Then switch there and back.
- If you have another launcher with such an icon, do the same with it.
- [ ] Did it close within 5 seconds, and did no other window flash up?
- [ ] Did Steam start only once after each switch?

### 23. Steam: remove an account while Steam runs, and while it is closed

About 4 min, check 1.

- You need two Steam accounts that may be signed out. If you have none, skip this step.
- Remove one of them in RASwitcher while Steam runs, and the other one while Steam is closed. Then start Steam and close it.
- [ ] Did both stay away, in RASwitcher and in the sign-in window of Steam?

### 24. Steam: change the account in its own window

About 3 min, check 1.

- In the menu of Steam, choose "Change Account" and take another account. Then open the window of RASwitcher.
- [ ] Does RASwitcher show the right account as signed in?
- [ ] Do the pictures of the Steam accounts appear in RASwitcher?

### 25. Steam: the menu of an account

About 6 min, check 1.

- Right-click an account that is not signed in and choose "Invisible". When Steam is open, look at your status in the list of friends.
- Right-click the other account and choose "Switch in offline mode". After that, switch to the first account with the normal button.
- Right-click the other account, choose "Switch and start a game" and take a small game without anti-cheat. Close the game and switch back.
- [ ] Were you invisible from the start, and never online for a moment?
- [ ] Did Steam start in offline mode without a question, and was it online again after the normal switch?
- [ ] Were all installed games in the list, and did the game start by itself with the right account?

### 26. Steam and Discord while Wallpaper Engine runs

About 2 min, check 1 and 3.

- This needs Wallpaper Engine. If you do not have it, skip this step. Close all games.
- Close Wallpaper Engine and start it from the library of Steam. If Windows has started it, it does not end with Steam, and RASwitcher asks nothing.
- Switch Discord there and back, if you have it. Then try to switch Steam, and press "Switch anyway".
- [ ] Did the switch of Discord ask nothing about a game?
- [ ] Did the question before the switch of Steam name Wallpaper Engine?

### 27. Steam: RASwitcher is ended in the middle of a switch

About 2 min, check 2.

- The same as the crash in part 1, if it was done with another launcher there.
- [ ] Did RASwitcher put the account from before back?
- [ ] Open the Steam yourself. Is the account from before signed in, without a password?

### 28. Epic Games: RASwitcher is ended in the middle of a switch

About 2 min, check 2.

- The same as the crash in part 1, if it was done with another launcher there.
- [ ] Did RASwitcher put the account from before back?
- [ ] Open the Epic Games yourself. Is the account from before signed in, without a password?

### 29. Xbox app: RASwitcher is ended in the middle of a switch

About 2 min, check 2.

- The same as the crash in part 1, if it was done with another launcher there.
- [ ] Did RASwitcher put the account from before back?
- [ ] Open the Xbox app yourself. Is the account from before signed in, without a password?

### 30. Microsoft Store: RASwitcher is ended in the middle of a switch

About 2 min, check 2.

- The same as the crash in part 1, if it was done with another launcher there.
- [ ] Did RASwitcher put the account from before back?
- [ ] Open the Microsoft Store yourself. Is the account from before signed in, without a password?

### 31. Xbox app: five switches in each direction

About 4 min, check 5.

- Switch the Xbox app ten times between two accounts.
- [ ] Did the Xbox app show the right account every time?
- [ ] Open the other one of the two apps. Does it still have its account?
- [ ] Was an open Xbox app open again after each switch?

### 32. Microsoft Store: five switches in each direction

About 4 min, check 5.

- Switch the Microsoft Store ten times between two accounts.
- [ ] Did the Microsoft Store show the right account every time?
- [ ] Open the other one of the two apps. Does it still have its account?
- [ ] Was an open Xbox app open again after each switch?

### 33. Xbox app: add an account and cancel it

About 2 min, check 5.

- Press "Add account" for the Xbox app. RASwitcher signs the Xbox app out by itself.
- When the Xbox app asks for a sign-in, press "Cancel" in RASwitcher.
- [ ] Did the display say what happens, from closing the app to the sign-in?
- [ ] Is the Xbox app open again with the account from before, without a password?
- [ ] Does the Microsoft Store still have the same account as before?

### 34. Xbox app: change the account in its own window

About 3 min, check 5.

- Sign out in the Xbox app and sign in with your second account. Look at the Microsoft Store. Then do the same the other way round, and go back to the accounts from before.
- [ ] Did the account of the Microsoft Store stay the same?
- [ ] Did the account of the Xbox app stay the same when you changed the one of the Store?
- [ ] Does RASwitcher show the right accounts for both?

### 35. Programs of the Xbox app and the Microsoft Store

About 1 min, check 5.

- Open the Xbox app and the Microsoft Store. The script writes down the names of their programs.

### 36. Albion Online

About 6 min, check 3.

- Add your second account, if it is not there yet. Switch to the first account, to the second one, and to the first one again. Give the second account a label with F2.
- Look at this: The second account is one that was never signed in on this PC.
- [ ] Did the launcher open with the right account each time, without a password?
- [ ] Is the other thing to look at right, as far as you could try it?

### 37. Arena Breakout: Infinite

About 6 min, check 3.

- Add your second account, if it is not there yet. Switch to the first account, to the second one, and to the first one again. Give the second account a label with F2.
- Look at this: The version from the website and the one from Steam both work. The folder launcher\Cache\TSF4G2 is below the folder with the program, and not beside it.
- [ ] Did the launcher open with the right account each time, without a password?
- [ ] Is the other thing to look at right, as far as you could try it?

### 38. Battle.net

About 6 min, check 3.

- Add your second account, if it is not there yet. Switch to the first account, to the second one, and to the first one again. Give the second account a label with F2.
- Look at this: Add an account and press Cancel: the browser is still signed in. After a switch, only the right mail address is in the sign-in window. The name of the account is right.
- [ ] Did the launcher open with the right account each time, without a password?
- [ ] Is the other thing to look at right, as far as you could try it?

### 39. Delta Force

About 6 min, check 3.

- Add your second account, if it is not there yet. Switch to the first account, to the second one, and to the first one again. Give the second account a label with F2.
- Look at this: The version from the website and the one from Steam both work. The folder launcher\Cache\TSF4G2 is below the folder with the program, and not beside it.
- [ ] Did the launcher open with the right account each time, without a password?
- [ ] Is the other thing to look at right, as far as you could try it?

### 40. Discord

About 6 min, check 3.

- Add your second account, if it is not there yet. Switch to the first account, to the second one, and to the first one again. Give the second account a label with F2.
- Look at this: It closes from its window, and also if only its icon next to the clock is there, with another window in front. The name and the picture are right.
- [ ] Did the launcher open with the right account each time, without a password?
- [ ] Is the other thing to look at right, as far as you could try it?

### 41. Discord Canary

About 6 min, check 3.

- Add your second account, if it is not there yet. Switch to the first account, to the second one, and to the first one again. Give the second account a label with F2.
- Look at this: The same as with Discord.
- [ ] Did the launcher open with the right account each time, without a password?
- [ ] Is the other thing to look at right, as far as you could try it?

### 42. Discord PTB

About 6 min, check 3.

- Add your second account, if it is not there yet. Switch to the first account, to the second one, and to the first one again. Give the second account a label with F2.
- Look at this: The same as with Discord.
- [ ] Did the launcher open with the right account each time, without a password?
- [ ] Is the other thing to look at right, as far as you could try it?

### 43. EA app

About 6 min, check 3.

- Add your second account, if it is not there yet. Switch to the first account, to the second one, and to the first one again. Give the second account a label with F2.
- Look at this: The name and the picture are right.
- [ ] Did the launcher open with the right account each time, without a password?
- [ ] Is the other thing to look at right, as far as you could try it?

### 44. Epic Games

About 6 min, check 3.

- Add your second account, if it is not there yet. Switch to the first account, to the second one, and to the first one again. Give the second account a label with F2.
- Look at this: Add an account and press Cancel. Do one switch while the PC has no internet. After that both logins still work.
- [ ] Did the launcher open with the right account each time, without a password?
- [ ] Is the other thing to look at right, as far as you could try it?

### 45. Epic Games (Legacy)

About 6 min, check 3.

- Add your second account, if it is not there yet. Switch to the first account, to the second one, and to the first one again. Give the second account a label with F2.
- Look at this: With both Epic launchers open, a switch in one leaves the other one open, with its EpicWebHelper.exe, and changes only its own accounts.
- [ ] Did the launcher open with the right account each time, without a password?
- [ ] Is the other thing to look at right, as far as you could try it?

### 46. Escape from Tarkov

About 6 min, check 3.

- Add your second account, if it is not there yet. Switch to the first account, to the second one, and to the first one again. Give the second account a label with F2.
- Look at this: A switch works without the game.
- [ ] Did the launcher open with the right account each time, without a password?
- [ ] Is the other thing to look at right, as far as you could try it?

### 47. GeForce NOW

About 6 min, check 3.

- Add your second account, if it is not there yet. Switch to the first account, to the second one, and to the first one again. Give the second account a label with F2.
- Look at this: The name is right. In Task Manager, GeForceNOWContainer.exe ends too when RASwitcher closes the launcher.
- [ ] Did the launcher open with the right account each time, without a password?
- [ ] Is the other thing to look at right, as far as you could try it?

### 48. GOG Galaxy

About 6 min, check 3.

- Add your second account, if it is not there yet. Switch to the first account, to the second one, and to the first one again. Give the second account a label with F2.
- Look at this: The picture of the account appears after a switch.
- [ ] Did the launcher open with the right account each time, without a password?
- [ ] Is the other thing to look at right, as far as you could try it?

### 49. Jagex

About 6 min, check 3.

- Add your second account, if it is not there yet. Switch to the first account, to the second one, and to the first one again. Give the second account a label with F2.
- Look at this: The login works after it was away.
- [ ] Did the launcher open with the right account each time, without a password?
- [ ] Is the other thing to look at right, as far as you could try it?

### 50. Magic Arena

About 6 min, check 3.

- Add your second account, if it is not there yet. Switch to the first account, to the second one, and to the first one again. Give the second account a label with F2.
- Look at this: The launcher starts the game. A switch while only the launcher is open works.
- [ ] Did the launcher open with the right account each time, without a password?
- [ ] Is the other thing to look at right, as far as you could try it?

### 51. Meta Horizon Link

About 6 min, check 3.

- Add your second account, if it is not there yet. Switch to the first account, to the second one, and to the first one again. Give the second account a label with F2.
- Look at this: A connected headset works after the switch. Oculus is nowhere in RASwitcher, also if the old program is still there.
- [ ] Did the launcher open with the right account each time, without a password?
- [ ] Is the other thing to look at right, as far as you could try it?

### 52. OBS Studio

About 6 min, check 3.

- Add your second account, if it is not there yet. Switch to the first account, to the second one, and to the first one again. Give the second account a label with F2.
- Look at this: Scenes and profiles come back. A new account begins with the scenes that are there.
- [ ] Did the launcher open with the right account each time, without a password?
- [ ] Is the other thing to look at right, as far as you could try it?

### 53. Oculus

About 6 min, check 3.

- Add your second account, if it is not there yet. Switch to the first account, to the second one, and to the first one again. Give the second account a label with F2.
- Look at this: A connected headset works after the switch.
- [ ] Did the launcher open with the right account each time, without a password?
- [ ] Is the other thing to look at right, as far as you could try it?

### 54. Origin

About 6 min, check 3.

- Add your second account, if it is not there yet. Switch to the first account, to the second one, and to the first one again. Give the second account a label with F2.
- Look at this: The picture of the account appears after a switch.
- [ ] Did the launcher open with the right account each time, without a password?
- [ ] Is the other thing to look at right, as far as you could try it?

### 55. PS Remote Play

About 6 min, check 3.

- Add your second account, if it is not there yet. Switch to the first account, to the second one, and to the first one again. Give the second account a label with F2.
- Look at this: Sign out inside the program, then switch: the saved login still works.
- [ ] Did the launcher open with the right account each time, without a password?
- [ ] Is the other thing to look at right, as far as you could try it?

### 56. Riot Games

About 6 min, check 3.

- Add your second account, if it is not there yet. Switch to the first account, to the second one, and to the first one again. Give the second account a label with F2.
- Look at this: It works with League of Legends and with VALORANT, whose service Vanguard keeps running. The name and the picture are right.
- [ ] Did the launcher open with the right account each time, without a password?
- [ ] Is the other thing to look at right, as far as you could try it?

### 57. Roblox

About 6 min, check 3.

- Add your second account, if it is not there yet. Switch to the first account, to the second one, and to the first one again. Give the second account a label with F2.
- Look at this: It works with the player and with the app.
- [ ] Did the launcher open with the right account each time, without a password?
- [ ] Is the other thing to look at right, as far as you could try it?

### 58. Rockstar

About 6 min, check 3.

- Add your second account, if it is not there yet. Switch to the first account, to the second one, and to the first one again. Give the second account a label with F2.
- Look at this: The name and the picture are right.
- [ ] Did the launcher open with the right account each time, without a password?
- [ ] Is the other thing to look at right, as far as you could try it?

### 59. Spotify

About 6 min, check 3.

- Add your second account, if it is not there yet. Switch to the first account, to the second one, and to the first one again. Give the second account a label with F2.
- Look at this: It closes from its window, and also if only its icon next to the clock is there, with another window in front.
- [ ] Did the launcher open with the right account each time, without a password?
- [ ] Is the other thing to look at right, as far as you could try it?

### 60. Telegram Desktop

About 6 min, check 3.

- Add your second account, if it is not there yet. Switch to the first account, to the second one, and to the first one again. Give the second account a label with F2.
- Look at this: It works with two accounts inside of one Telegram, and with Telegram in a folder of your own choice.
- [ ] Did the launcher open with the right account each time, without a password?
- [ ] Is the other thing to look at right, as far as you could try it?

### 61. Ubisoft Connect

About 6 min, check 3.

- Add your second account, if it is not there yet. Switch to the first account, to the second one, and to the first one again. Give the second account a label with F2.
- Look at this: Closing its window ends the program a little later. A game shows the right account. The name and the picture are right.
- [ ] Did the launcher open with the right account each time, without a password?
- [ ] Is the other thing to look at right, as far as you could try it?

### 62. WhatsApp

About 6 min, check 3.

- Add your second account, if it is not there yet. Switch to the first account, to the second one, and to the first one again. Give the second account a label with F2.
- Look at this: The chats of the other account are not shown.
- [ ] Did the launcher open with the right account each time, without a password?
- [ ] Is the other thing to look at right, as far as you could try it?

### 63. Notification: the example in Settings

About 1 min, check 4.

- In Settings, turn on "Warn me ... days before a login ends" first. Turn it off again at the end if it was off before.
- In Settings, press "Show an example". Press its button. Show it once more and press "Later". Show it twice in a row.
- [ ] Did the button only open the window, and did "Later" only close the notification?
- [ ] Did the second example take the place of the first one in the notification center (Win+N)?
- [ ] Is the text complete, with the name and the icon of RASwitcher?

### 64. Notification: a real one, with a special name

About 5 min, check 4.

- The script asks you to turn on the warning in Settings, and at the end to turn it off again.
- Give the Steam account that ends first a long label with < & " and an emoji. The script shows the notification for it.
- Click on the text of the notification, and not on its button. RASwitcher opens.
- [ ] Does the notification show the label correctly, and the picture of the account?
- [ ] Did the click only open the window, without a renewal?

### 65. While you're away: a locked PC renews by itself

About 6 min, check 4.

- This needs a Steam login with fewer than 60 days left. If you have none, skip this step.
- In Settings, choose "While you're away" for "Renew automatically". Close all games and lock the PC with Win+L.
- The daily check starts at 12:00, 16:00 and 20:00. A renewal begins within a minute while the PC is locked. Come back in the middle of it.
- At the end, choose "Off" for "Renew automatically" again if it was off before.
- [ ] Is the account from before signed in to Steam?
- [ ] Does RASwitcher show more days for the renewed login? (If you came back early, "I cannot tell".)

### 66. Looks: corners, icon, names and pictures

About 3 min, check 9.

- The script opens a window with 30 made-up accounts. Maximize it, restore it, and pull it to an edge of the screen.
- [ ] Are the corners round on Windows 11 (square on Windows 10), also after maximize and restore?
- [ ] Is the icon sharp in the taskbar, in Alt+Tab and in Explorer?
- [ ] Are Arabic, Chinese and Japanese names and emoji shown correctly?
- [ ] Do all pages look like the pictures that you know from the design?

### 67. Looks: scales of the screen

About 3 min, check 9.

- In the display settings of Windows, choose 100%, 150% and 200%, one after the other. With two screens, move the window between them.
- Choose the scale from before again.
- [ ] Were text and pictures sharp each time, and was everything inside of the window?

### 68. Everything with the keyboard

About 5 min, check 9.

- Do not use the mouse. Use Tab, the arrow keys, Enter, Escape, F2 for the label, and typing for the search.
- F9 shows the next message of the app, and Shift+F9 the one before. Read a few of them.
- [ ] Could you switch, add, cancel, change a label, remove an account and open each page?
- [ ] Could you always see which button has the keyboard?
- [ ] Were the messages easy to understand?

### 69. The pages in the smallest window

About 5 min, check 9.

- Make the window as small as it can be. Open "Stats", "Add launcher", "Settings", the import page, and "Add account" in Microsoft Store.
- Stats: press "Clear". Turn the stats off and on in Settings. Add launcher: turn launchers on and off, and try to turn off the last one.
- Import: tick accounts, look at the number on the button, and import. Microsoft Store: add an account that Windows knows, then "Cancel".
- [ ] Could you scroll to everything, and was no text cut off?
- [ ] Did "Clear" ask first, and could the last launcher not be turned off?
- [ ] Did the import page show "Already here", "Needs a new sign-in" and the right number on its button?
- [ ] Did the page with the Microsoft accounts show "Already here" or "Add" for each account?

### 70. Animations turned off in Windows

About 2 min, check 9.

- In Windows Settings, Accessibility, Visual effects, turn "Animation effects" off. Switch an account in the made-up window.
- Turn the animations on again afterwards, if they were on.
- [ ] Did the dots and bars of the display jump to their new state, without moving?

### 71. Coming back to the window

About 1 min, check 9.

- Open a launcher and RASwitcher. Go to another window and come back to RASwitcher a few times.
- [ ] Did the window react at once each time, with the right signed-in account?

### 72. Choosing a picture and a program

About 2 min, check 9.

- Press "Change" for an account, choose a picture, save it, and take it away again. On "Add launcher", press "Choose program" and then "Cancel".
- [ ] Did the window of Windows open above RASwitcher each time, and did RASwitcher go on working behind it?
- [ ] Did your picture appear, and the old one come back?

### 73. The icon next to the clock

About 3 min, check 9.

- Close the window. Right-click the icon next to the clock and switch an account in its menu, and then back.
- In Task Manager, restart "Windows Explorer". Then click the icon.
- [ ] Did the menu show the accounts used last, also with an & or a long name?
- [ ] Did the switch work without the window?
- [ ] Did the icon come back after the restart of Explorer, and did the click open the window?

### 74. Start RASwitcher twice

About 1 min, check 9.

- Minimize RASwitcher and start it from the Start menu. Then close its window and start it once more.
- [ ] Did the window come to the front each time, with only one icon next to the clock?

### 75. Start with Windows

About 4 min, check 8.

- Turn on "Start with Windows" in Settings, sign out of Windows and sign in again. Start test.cmd again afterwards.
- Turn it off in Task Manager, "Startup apps", and look at the switch in Settings. Turn it off in Settings.
- [ ] Was only the icon there after the sign-in to Windows, without a window?
- [ ] Did the setting still work after you had turned it off in Task Manager?

### 76. Task Manager ends RASwitcher with "End process tree"

About 1 min, check 2.

- Open a launcher through RASwitcher with a switch. In Task Manager, Details, right-click raswitcher.exe and choose "End process tree".
- Start RASwitcher again, and switch back if needed.
- [ ] Did the launcher stay open?

### 77. Quit during a switch

About 2 min, check 2.

- Switch any launcher to another account. The script asks RASwitcher to end in the middle of the switch.
- RASwitcher may end only after the switch. Then the script opens it again, and you switch back.
- [ ] Did the launcher open with the right account both times, without a password?

### 78. A full-screen game, a borderless game and a maximized window

About 4 min, check 1.

- Start a game without anti-cheat in full screen, press Alt+Tab, and try to switch Steam. Do the same with a borderless game. Press "Cancel" each time.
- Then maximize a browser and switch there and back.
- [ ] Did RASwitcher ask before it did something, both with the full-screen game and with the borderless one?
- [ ] Did it not ask because of the maximized browser?

### 79. Pictures from the internet

About 2 min, check 3.

- Look at an account of Riot, Ubisoft Connect, Discord or Rockstar in RASwitcher. Turn the internet off, quit RASwitcher and open it again. Turn the internet on again.
- [ ] Did the picture appear a few seconds after the window opened?
- [ ] Was it still there without internet?

## Part 3. Could: a second Windows account, a virtual machine, and rare cases

### 80. Narrator reads the window

About 10 min, check 9.

- Start Narrator with Ctrl+Win+Enter. Go through the accounts, all pages, a switch and a message (F9) with the keyboard.
- [ ] Did Narrator read the name of every button, and the accounts with their dates?
- [ ] Did it read the steps of a switch?
- [ ] Were the pages Stats, Add launcher, Microsoft accounts and Import from TcNo read completely?

### 81. Windows 10 in a virtual machine

About 20 min, check 5 and 9.

- Do the steps for the Xbox app, the Microsoft Store and the looks on Windows 10, version 22H2.
- [ ] Did everything work there, with square corners?

### 82. A second Windows account without administrator rights

About 20 min, check 8 and 4.

- Sign in to another Windows account that has no administrator rights and no accounts in RASwitcher. Do this whole step there, and never in your own Windows account.
- Install RASwitcher there with the installer that has the higher number, from the folder "files". Open it and turn off "Keep usage stats" in Settings.
- Uninstall it in the Settings of Windows, Apps. It asks "Delete your saved accounts and settings?". Answer No, install it again and look at the setting. Then uninstall it once more, answer Yes, and install it again.
- With a Steam account there, turn on "Warn me ... days before a login ends" in Settings. Look at 12:00, 16:00 or 20:00 whether "RASwitcher login check" has run in the Task Scheduler.
- [ ] Did it work without the question of Windows for administrator rights?
- [ ] After No, was "Keep usage stats" still off, and after Yes, was it on again?
- [ ] Did the daily task run there?

### 83. A launcher that is open in another Windows account

About 10 min, check 3.

- Open a launcher in a second Windows account, and leave that account signed in. Try to switch this launcher in the first one.
- Start a switch in the second account, and try one in the first account at the same time.
- [ ] Did the launcher in the other account stay open, and did RASwitcher say why it did nothing?
- [ ] Did it say that it is busy in the other account?

### 84. Restart as administrator with the password of another Windows account

About 10 min, check 3.

- In a Windows account without administrator rights, run a launcher as administrator and try to switch it. Press "Restart as administrator" and type the password of the other account.
- Do the same once more while Explorer is ended in Task Manager. Afterwards start Explorer again with "Run new task", explorer.exe.
- [ ] Did nothing change for the wrong Windows user?
- [ ] Did the launcher never start with administrator rights or for the other user?

### 85. RASwitcher itself runs as administrator

About 5 min, check 3.

- Quit RASwitcher and start it as administrator. Switch a launcher there and back. Look at Task Manager, Details, column "Elevated".
- End Explorer in Task Manager and switch once more. Then start Explorer again with "Run new task", explorer.exe.
- [ ] Was the launcher not elevated?
- [ ] Without Explorer, did the launcher not start at all?

### 86. The question for administrator rights stays open for a long time

About 4 min, check 3.

- Run Steam as administrator and switch. Press "Restart as administrator", wait almost 2 minutes at the question of Windows, and then press Yes.
- [ ] Did RASwitcher start normally and do nothing, with the login as before?

### 87. A launcher that always needs administrator rights

About 3 min, check 3.

- If one of your launchers asks for administrator rights at each start, switch it. Answer No once, and Yes once.
- [ ] Did Yes start it, and did RASwitcher say after No that Windows did not allow it?

### 88. Services with and without administrator rights

About 5 min, check 3.

- Switch a launcher with a service (EA app, GOG Galaxy, Meta Horizon Link, Rockstar, Ubisoft Connect), once normally and once with RASwitcher as administrator.
- [ ] Did the launcher work afterwards both times?

### 89. Empty and missing registry values

About 5 min, check 3.

- Look at the values of Albion Online in regedit before and after a switch there and back. Do not write them down.
- [ ] Is a value that was empty still empty, and is one that was missing still missing?

### 90. Steam: without "Remember me"

About 6 min, check 1 and 4.

- You need a Steam account that may be signed out. Add it in RASwitcher and sign in without "Remember me". Then add it again with "Remember me".
- Switch away from it and back each time.
- [ ] Without "Remember me", did RASwitcher say that the login lasts only 30 days, or ask for a new sign-in at the next switch?
- [ ] With "Remember me", did it show a number of days after the next start of Steam?

### 91. Steam: a login that Steam refuses

About 6 min, check 1 and 4.

- In Settings, turn on "Warn me ... days before a login ends" first. Turn it off again at the end if it was off before.
- On the web page of Steam, sign one account out on all devices. It has to be one that may be signed out. Then switch to it in RASwitcher, and renew it from a warning.
- If a warning and "needs a new sign-in" come on the same day, look at the notification center.
- [ ] Did RASwitcher say that this account needs a new sign-in, and could you go back to the other one?
- [ ] Did Steam show no window during the renewal?
- [ ] Did both notifications stay next to each other?

### 92. Steam: a switch while Steam updates itself

About 5 min, check 1.

- When Steam loads an update of itself, try to switch.
- [ ] Did RASwitcher wait for the update and then go on by itself?

### 93. Steam: names of its own files

About 2 min, check 1.

- Open the folder of Steam in Explorer. Look into "logs" and into "config\avatarcache". Write no names down.
- [ ] Is there a file "connection\_log.previous.txt" in "logs", if the log was full once?
- [ ] Are the pictures in "avatarcache" named with a number of 17 digits and ".png"?

### 94. Steam: renew a login with 60 days or more

About 4 min, check 4.

- If the renewal in part 1 was done with such a login, look at its days now.
- [ ] Did RASwitcher say that Steam did not renew it, and are the days as before?

### 95. Coming back during an automatic renewal

About 5 min, check 4.

- With "While you're away" and a login with fewer than 60 days left, leave the PC unlocked for more than 5 minutes at 12:00, 16:00 or 20:00. Touch the mouse when Steam opens.
- At the end, choose "Off" for "Renew automatically" again if it was off before.
- [ ] Did the renewal end after the current account, with the account from before signed in again?

### 96. "Quit completely" while a check waits, and during a renewal

About 5 min, check 4.

- In Settings, choose "Quit completely" for "When I close this window" and "While you're away" for "Renew automatically". You need a login with fewer than 60 days left.
- After 12:00, 16:00 or 20:00 the check waits until nobody uses the PC. Close the window of RASwitcher then, and look for raswitcher.exe in Task Manager, Details.
- Close the window once more while Steam is open for a renewal. At the end, set both settings back.
- [ ] While the check waited, did RASwitcher end at once?
- [ ] During the renewal, did it end only after the account from before was signed in to Steam again?

### 97. Renew from the notification while Steam runs as administrator

About 5 min, check 4.

- In Settings, turn on "Warn me ... days before a login ends" first. Turn it off again at the end if it was off before.
- Run Steam as administrator, and press "Renew now" in a warning. Agree to the restart as administrator.
- [ ] Did the renewal run, and does Steam run without administrator rights afterwards?

### 98. The daily task on normal days

About 5 min, check 4.

- In Settings, turn on "Warn me ... days before a login ends" for these days. Turn it off again at the end if it was off before.
- Look at "RASwitcher login check" in the Task Scheduler after a few days: at 12:00, 16:00 and 20:00, after the PC was off at 12:00, with a locked screen, on battery, and right after the sign-in to Windows.
- [ ] Did it run each time, or as soon as the PC was on again?
- [ ] If a login was due, did the notification come within 10 minutes after the sign-in to Windows?
- [ ] After "Later", did it come again on the next day?
- [ ] Does the button of an old notification only open the window?

### 99. Xbox: a running game and a running installation

About 10 min, check 5.

- A switch restarts the service of Xbox games. This can break an installation, so use a small game that you can install again.
- Try to switch the Xbox app while an Xbox game runs, and then while a game is installed.
- [ ] Did RASwitcher refuse the switch while the game was running?
- [ ] Did the installation go on after the switch?

### 100. Import: more kinds of TcNo

About 10 min, check 6.

- Import while the window of TcNo is open. Import a large login, such as one of Discord, and move the window during the copy.
- Turn on the encryption of saved accounts in TcNo and open the import page. Turn it off and import.
- With "Choose folder", take the folder of a portable TcNo and the one of the last C# version.
- [ ] Did the accounts come each time, and does TcNo work as before?
- [ ] Did the page say that TcNo has encrypted its accounts, and remind you of the encryption after the import?
- [ ] Could the window be moved during the copy, and did the seconds go on?
- [ ] Did the folder of the portable TcNo and the one of the C# version work?
- [ ] Did the pictures of the accounts come along, without the default pictures of TcNo?

### 101. Update: when something is in the way

About 10 min, check 7.

- Install the test version again from the folder "files", and start this update by hand as in part 1. Hold raswitcher.exe with a second Windows account that runs it, so that the installer cannot replace it.
- Another time, end RASwitcher in Task Manager while the installer waits. At the end, install the version for users again.
- [ ] Did the installer say after 3 minutes that RASwitcher is still busy, without changing anything?
- [ ] Did the installer go on when RASwitcher was ended?
- [ ] Did Microsoft Defender not stand in the way?

### 102. Update from the real GitHub

About 3 min, check 7.

- After the first public release, install an older version and wait for the button "Update to ...". A window that stays open shows it a day later, when you come back to it.
- [ ] Did the button come by itself, and did the update work?

### 103. Behind a proxy, and with a slow connection

About 5 min, check 3.

- With a proxy in the settings of Windows, look at the pictures of accounts. With a slow connection, close the window while a picture loads and look at raswitcher.exe in Resource Monitor.
- [ ] Did the pictures come through the proxy?
- [ ] Did the connection end within 10 seconds, and did no new one follow?

### 104. The PC stays awake during a job

About 3 min, check 3.

- Press "Add account" in RASwitcher and wait. In a terminal with administrator rights, run "powercfg /requests". Then press "Cancel" and run it again.
- [ ] Was raswitcher.exe in the list during the job, and gone afterwards?

### 105. The window was on a screen that is gone

About 2 min, check 9.

- Move RASwitcher to a second screen, close the window, unplug the screen, and open the window again.
- [ ] Can you reach the whole window?

## Where the numbered checks of the design are

| Check | Steps |
| --- | --- |
| 1 | 3, 4, 19, 20, 21, 22, 23, 24, 25, 26, 78, 90, 91, 92, 93 |
| 2 | 10, 27, 28, 29, 30, 76, 77 |
| 3 | 2, 6, 7, 8, 9, 11, 12, 13, 18, 26, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 79, 83, 84, 85, 86, 87, 88, 89, 103, 104 |
| 4 | 5, 63, 64, 65, 82, 90, 91, 94, 95, 96, 97, 98 |
| 5 | 12, 13, 31, 32, 33, 34, 35, 81, 99 |
| 6 | 14, 100 |
| 7 | 15, 101, 102 |
| 8 | 1, 16, 75, 82 |
| 9 | 66, 67, 68, 69, 70, 71, 72, 73, 74, 80, 81, 105 |
| 10 | 2, 3, 17, 19 |
