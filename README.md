<img src="docs/images/logo.svg" alt="OffNet Vault. Disconnected by design." width="440">

# OffNet Vault

Find, save and use AI models, books and tools without the internet. OffNet Vault is a Windows app that keeps your library in one folder on your own drive.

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

Get the newest version from the [Releases page](../../releases). You need Windows 10 or 11, 64-bit. If the app says that the Visual C++ runtime is missing, get the X64 file from [Microsoft's page](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist).

| File | Choose it if |
| --- | --- |
| `...-Windows-x64.zip` | You want one folder you can put anywhere. **Best for a first try.** |
| `...-Setup.exe` | You want a Start menu shortcut for your Windows account. It can also bring your settings from an older version. |
| `.sha256` files | You want to check that a download arrived intact. |

**Windows may warn you.** The app is not signed yet, so Windows shows an unknown publisher and may stop it. Download it only from this page. If you are unsure, wait for a signed version. Please do not turn off Windows protection.

## First steps

1. Extract the whole ZIP, then open **OffNet Vault.exe**. With the Setup file, choose **Install**, then **Open now**.
2. Choose **Create a Vault** and pick a new folder for your library.
3. Open **Help me choose** and start with something small.

The [quick start](docs/QUICK-START.md) covers this on one page, including how to move to a newer version.

## Good to know

- This is an early version made by one person. Keep a second copy of anything important.
- Models and books can be many gigabytes. Each one has its own license, so check it before sharing files.
- A matching checksum shows that a file arrived intact. It does not prove that a file is safe.
- Some AI models need a separate app and a strong PC to run. You can still save them.
- Windows only for now.

## License

OffNet Vault is free software under the [GNU General Public License](LICENSE), version 3 or any later version. Anyone may use, share and change it. If you share a changed version, share its source code too. It comes with no warranty.

Using the app does not require you to accept or sign anything. The software it includes keeps its own licenses, listed in the [third-party notices](assets/THIRD-PARTY-NOTICES.txt). Models, books and tools you download have their own licenses as well.

## Help and more

[Report a problem](../../issues/new/choose) · [What changed](CHANGELOG.md) · [Privacy](PRIVACY.md) · [Security](SECURITY.md) · [Build it yourself](docs/BUILDING.md)
