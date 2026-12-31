# Quick start

One page for your first try. The same steps are in `START HERE.txt` inside the download.

## What you need

- **Windows:** Windows 10 or 11, 64-bit, with Microsoft Edge WebView2 and the Visual C++ x64 runtime. Most PCs already have both. The app tells you if one is missing. Get the Visual C++ runtime from [Microsoft's page](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist) and choose the X64 file.
- **Linux:** a 64-bit PC with Ubuntu 22.04, Linux Mint 21, Debian 12, Fedora 36 or newer, and WebKitGTK 4.1. The app shows the line that installs it if it is missing.
- Free space for what you want to save.

## Start on Windows

1. Download the ZIP from the [Releases page](../../../releases).
2. Right-click it, choose **Extract All** and pick a folder such as Documents.
3. Open **OffNet Vault.exe**. Keep the **App** folder next to it.
4. Choose **Create a Vault**. Pick a new folder for your library, outside the program folder. Already have a Vault? Pick its folder and the app offers to open it. Nothing in it has to be deleted.

**Using the Setup file instead?** Open it, choose **Install**, then **Open now**. From then on, open OffNet Vault from the Start menu.

![Welcome screen](images/welcome.png)

**If Windows shows a warning,** that is because the app is not signed yet. Check that you got it from the Releases page. If anything looks wrong or you are unsure, stop there. Do not turn off Windows protection.

## Start on Linux

**Ubuntu, Mint and Debian:** download the `.deb` file from the [Releases page](../../../releases), open it with the software app and choose **Install**. If that does not work, open a terminal in the folder with the file and enter:

```sh
sudo apt install ./OffNet-Vault-*-Linux-x64.deb
```

Then open OffNet Vault from the app menu.

**Any other system:** download the `.tar.gz` file, unpack the whole folder somewhere in your home folder and open **offnet-vault** in it. Keep the **App** folder next to it. To add it to your app menu, open a terminal in the folder and enter `./add-to-menu.sh`.

Choose **Create a Vault** as above. Never start the app with `sudo`. It does not need administrator rights.

If the window does not open, enter `offnet-vault --browser` in a terminal, or `./offnet-vault --browser` in the unpacked folder. It uses your browser and shows a temporary password.

## Save your first item

1. Open **Download & Store**. It starts with a few suggestions. The other tabs list AI models, books and software in groups you can open.
2. Pick something small. Open it to see its source, size and checks. **Help me choose** can suggest one.
3. Choose **Add**, then **Review files**.
4. Switch from Offline to Online, then approve the download.
5. Switch back to Offline when it finishes. The item stays in **My library**.

**Changed your mind?** Pause the download, then choose **Cancel** in **Downloads**. It asks first, then deletes what was saved so far.

**What the colors mean.** Red means a rule stops the download. Amber is advice and the choice is yours. Grey means there is no result yet.

## See what is newer

Open **Settings**, then **Newer versions**. Switch to Online and choose **Check for newer versions**. Green means there is a newer version of something you saved. A thumbs up means yours is up to date. **Get new version** shows the source, size and folder before you approve. The copy you have stays where it is.

## Move to a newer version of the app

Your library is its own folder and stays where it is. Finish or pause downloads and close OffNet Vault first.

**With the Setup file,** open the new one and choose **Install and copy my settings**. This brings your settings, favorites, queue and the items you added. If there are several older versions, pick the one you want to carry on with. The older version stays as it is.

**With the `.deb` file,** install the new one the same way. Your settings stay.

**With the ZIP or the `.tar.gz` file:**

1. Extract the new version beside the old one. Do not open it yet.
2. Copy the **App\State** folder from the old version into the **App** folder of the new one. If there is an **App\PreviewState** folder, copy that too.
3. Open the new version.

Check that your library and favorites are there. Keep the old version until you are happy, and use only one at a time.

**Opened the new version first?** Then the models and other items you added yourself are not listed yet. Their files are still in your library. Close the new version, rename its **App\State** folder and copy the old **App\State** there.

If you used Setup, each version has its own folder. To see them, type `%LOCALAPPDATA%` in the address bar of File Explorer.

## Remove it

**Installed the `.deb` file?** Enter `sudo apt remove offnet-vault`. Your settings stay in `~/.local/share/offnet-vault`.

**Otherwise,** close the app and delete the program folder. If you used Setup, open the same Setup file again and choose **Remove** instead. It asks once more first and can put the program back later. Your library folder is never removed for you. Your settings are in **App\State**, so keep that folder if you might come back.

## Check a download (optional)

In PowerShell, in the folder with the file:

```powershell
Get-FileHash .\OffNet-Vault-*-Windows-x64.zip
```

On Linux, in a terminal:

```sh
sha256sum OffNet-Vault-*-Linux-x64.*
```

Compare the result with the matching `.sha256` file on the Releases page. Small and capital letters make no difference. If they differ, delete the file and download it again.
