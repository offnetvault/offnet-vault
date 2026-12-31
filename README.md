<img src="docs/images/logo.svg" alt="OffNet Vault. Disconnected by design." width="440">

# OffNet Vault

Find, save and use AI models, books and tools without the internet. OffNet Vault is an app for Windows and Linux that keeps your library in one folder on your own drive.

![My library, empty and ready](docs/images/library.png)

- **You decide.** It starts Offline. Nothing downloads until you review the files and approve them.
- **Plain checks.** Before you choose, it shows where a file comes from, what was checked and what is only advice.
- **Works offline.** Read saved books, such as Wikipedia, and search your library with no connection.
- **See what is newer.** When you ask, it compares your saved models and programs with GitHub and Hugging Face. Your copy stays as it is.
- **No account.** No sign-in, no ads and no usage reports.

| Browse and choose | See what was checked |
| --- | --- |
| ![Download & Store](docs/images/store.png) | ![Details with security information](docs/images/details.png) |

**Get an AI model in three steps.** Search by name, choose a version explained in plain words, then review and approve. The picture uses made-up examples.

![Choosing a version of a model](docs/images/find-model.png)

## Download

Get the newest version from the [Releases page](../../releases). The `.sha256` files there are for checking that a download arrived intact.

**Windows 10 or 11, 64-bit**

| File | Choose it if |
| --- | --- |
| `...-Windows-x64.zip` | You want one folder you can put anywhere. **Best for a first try.** |
| `...-Windows-x64-Setup.exe` | You want a Start menu shortcut for your Windows account. It can also bring your settings from an older version. |

If the app says that the Visual C++ runtime is missing, get the X64 file from [Microsoft's page](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist).

**Windows may warn you.** The app is not signed yet, so Windows shows an unknown publisher and may stop it. Download it only from this page. If you are unsure, wait for a signed version. Please do not turn off Windows protection.

**Linux, 64-bit PC:** Ubuntu 22.04, Linux Mint 21, Debian 12, Fedora 36 or newer

| File | Choose it if |
| --- | --- |
| `...-Linux-x64.deb` | You use Ubuntu, Mint or Debian. It adds OffNet Vault to your app menu. |
| `...-Linux-x64.tar.gz` | You use another system, or want one folder you can put anywhere. |

The window needs WebKitGTK 4.1. The `.deb` file brings it along. Otherwise the app shows the line that installs it.

## First steps

1. **Windows:** extract the whole ZIP, then open **OffNet Vault.exe**. With the Setup file, choose **Install**, then **Open now**.

   **Linux:** open the `.deb` file and choose **Install**, then open OffNet Vault from the app menu. With the `.tar.gz` file, unpack the whole folder and open **offnet-vault** in it.
2. Choose **Create a Vault** and pick a new folder for your library.
3. Open **Help me choose** and start with something small.

The [quick start](docs/QUICK-START.md) covers this on one page, including how to move to a newer version.

## Good to know

- This is an early version made by one person. Keep a second copy of anything important.
- Models and books can be many gigabytes. Each one has its own license, so check it before sharing files.
- A matching checksum shows that a file arrived intact. It does not prove that a file is safe.
- Some AI models need a separate app and a strong PC to run. You can still save them.
- The Linux version is new and was tested on Ubuntu 22.04. It does not show drive health and does not scan for viruses. There is no Mac version yet.

## License

OffNet Vault is free software under the [GNU General Public License](LICENSE), version 3 or any later version. Anyone may use, share and change it. If you share a changed version, share its source code too. It comes with no warranty.

Using the app does not require you to accept or sign anything. The software it includes keeps its own licenses, listed in the [third-party notices](assets/THIRD-PARTY-NOTICES.txt). Models, books and tools you download have their own licenses as well.

## Help and more

Questions or a problem? Choose **Report a problem** in the app, or write to support@offnetvault.com. Please leave out passwords and private file names.

OffNet Vault is free, and every feature stays free. If it helps you, you can [support it on Ko-fi](https://ko-fi.com/offnetvault).

[Report a problem on GitHub](../../issues/new/choose) · [What changed](CHANGELOG.md) · [Privacy](PRIVACY.md) · [Security](SECURITY.md) · [Build it yourself](docs/BUILDING.md)
