# Quick start

One page for your first try. The same steps are in `START HERE.txt` inside the download.

## What you need

- Windows 10 or 11, 64-bit.
- Microsoft Edge WebView2 and the Visual C++ x64 runtime. Most PCs already have both. The app tells you if one is missing.
- Free space for what you want to save.

## Start

1. Download the ZIP from the [Releases page](../../../releases/latest).
2. Right-click it, choose **Extract All** and pick a folder such as Documents.
3. Open **Offline Vault.exe**. Keep the **App** folder next to it.
4. Choose **Create a Vault**. Pick a new folder for your library, outside the program folder.

**Using the Setup file instead?** Open it, choose **Install**, then **Open now**. From then on, open Offline Vault from the Start menu.

![Welcome screen](images/welcome.png)

**If Windows shows a warning,** that is because the app is not signed yet. Check that you got it from the Releases page. If anything looks wrong or you are unsure, stop there. Do not turn off Windows protection.

## Save your first item

1. Open **Download & Store**. It starts with a few suggestions. The other tabs list AI models, books and software in groups you can open.
2. Pick something small. Open it to see its source, size and checks. **Help me choose** can suggest one.
3. Choose **Add**, then **Review files**.
4. Switch from Offline to Online, then approve the download.
5. Switch back to Offline when it finishes. The item stays in **My library**.

**What the colors mean.** Red means a rule stops the download. Amber is advice and the choice is yours. Grey means there is no result yet.

## Move to a newer version

Your library is its own folder and stays where it is.

1. Finish or pause downloads and close Offline Vault.
2. Extract the new version beside the old one. Do not open it yet.
3. Copy the **App\State** folder from the old version into the **App** folder of the new one. If there is an **App\PreviewState** folder, copy that too. This brings your settings, favorites, queue and the items you added.
4. Open the new version. Check that your library and favorites are there.
5. Keep the old folder until you are happy. Use only one version at a time.

If you used Setup, each version has its own folder. To see them, type `%LOCALAPPDATA%` in the address bar of File Explorer.

## Remove it

Close the app and delete the program folder. If you used Setup, open the same Setup file again and choose **Remove** instead. It asks once more first and can put the program back later. Your library folder is never removed for you. Your settings are in **App\State**, so keep that folder if you might come back.

## Check a download (optional)

In PowerShell, in the folder with the file:

```powershell
Get-FileHash .\Offline-Vault-*-Windows-x64.zip
```

Compare the result with the matching `.sha256` file on the Releases page. If they differ, delete the file and download it again.
