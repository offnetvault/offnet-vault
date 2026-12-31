# Privacy

OffNet Vault has no accounts, ads, analytics or usage reports. The project receives nothing about you or your library, except a report that you send yourself.

**What stays on your PC.** Your library is in the folder you choose. Settings, favorites, reading positions, history and the download queue are in the program's `App\State` folder. If you installed the `.deb` file on Linux, they are in `~/.local/share/offnet-vault`. Neither is encrypted. If you ask Setup to copy your settings from an older version, that copy stays on your PC too.

**This PC's memory.** The AI models list, Local AI and Computers read how much memory and graphics memory this PC has, to say whether a model should fit. The reading stays in the open window. It is saved only if you save a computer profile, and it is never sent.

**When it uses the internet.** Only when you turn on Online or Restricted mode and approve an action, such as a search or a download. The site you connect to, such as Hugging Face, GitHub or Kiwix, sees your IP address and the file or project you ask for, as with any browser. A check for newer versions sends the names of the listed projects. Their own privacy rules apply.

**Your own browser.** `Open Vault.cmd` on Windows and `offnet-vault --browser` on Linux open Vault in your normal browser instead of its own window. Pages in your books cannot contact websites on their own there either. The browser itself may still go online, for example for updates or sync. Its own privacy rules apply.

**Windows Defender.** If you ask for a Defender scan, Windows may contact Microsoft or send a sample, depending on your Windows settings. On Linux, Vault does not scan for viruses.

**Reports.** You write a report, check the whole text and approve it. The app does not send it. It opens your own email app with the text, or copies it, or saves it as a text file. If you send it, the project receives the text and your email address, and uses them only to answer you and to fix the problem. Your email provider's own privacy rules apply. Anything you post in a GitHub issue is public.

**Donations.** Donate leads to a page on Ko-fi, which has its own privacy rules. The app opens it only in Online mode and after a click, and adds nothing about you.

**Before you share files.** Settings, exports and backup lists can contain folder names and titles. Do not attach the `App\State` folder to a report.
