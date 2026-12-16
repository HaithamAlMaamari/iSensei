# Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

Status: iSensei has applied to SignPath Foundation. Until the project is accepted, Windows releases are unsigned; see [installing.md](installing.md) for what that means.

## What gets signed

- Only the Windows installer and the programs built from this repository's own source: the app (`isensei.exe`), the helper (`isensei-sidecar.exe`) and the uninstaller.
- Builds come only from the **Release** workflow in this repository's GitHub Actions, from a commit on `main`. Nothing is signed from a personal computer.
- Third-party files bundled with the helper (the Python runtime and libraries) are not signed by this project. They keep their own authors' signatures, where they have one.
- Every signing request is approved by hand before the release is published.

## Team

| Role       | Who                                                     |
| ---------- | ------------------------------------------------------- |
| Committers | [HaithamAlMaamari](https://github.com/HaithamAlMaamari) |
| Reviewers  | [HaithamAlMaamari](https://github.com/HaithamAlMaamari) |
| Approvers  | [HaithamAlMaamari](https://github.com/HaithamAlMaamari) |

Changes reach `main` only through pull requests that pass the required checks. All team members must use multi-factor authentication for GitHub and SignPath.

## Privacy

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.

iSensei sends a question to an AI model only when the user asks one: a screenshot of the one app window the question is about (with passwords and other secrets hidden), its list of controls and the question, to the model providers the user chose, with the user's own API keys. In local-only mode nothing leaves the computer. Details: [privacy.md](privacy.md).

## Check a download

In PowerShell:

```powershell
Get-AuthenticodeSignature .\iSensei_<version>_x64-setup.exe | Format-List Status, SignerCertificate
```

A signed file shows `Status : Valid` and a certificate issued to SignPath Foundation. Each release also lists the installer's SHA-256 checksum.
