# Code signing policy

Status: Windows releases are **not code-signed** for now. iSensei applied for SignPath Foundation's free signing for open-source projects and was not accepted. Until a certificate is in place, expect a SmartScreen warning; see [installing.md](installing.md) for what that means. The rules below apply to the releases built today and to signing once it is added.

## What gets signed (once signing is added)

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

Changes reach `main` only through pull requests that pass the required checks. All team members must use multi-factor authentication for GitHub and for any signing service.

## Privacy

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.

iSensei sends a question to an AI model only when the user asks one: a screenshot of the one app window the question is about (with passwords and other secrets hidden), its list of controls and the question, to the model providers the user chose, with the user's own API keys. With "Guide me step by step" ticked, it asks again after each step until the task is done or the user stops it. In local-only mode nothing leaves the computer. Details: [privacy.md](privacy.md).

## Check a download

In PowerShell:

Compare the installer's SHA-256 checksum with the `.sha256` file on the release page. In PowerShell:

```powershell
Get-FileHash .\iSensei_<version>_x64-setup.exe -Algorithm SHA256
```

The two must match. Once releases are signed, `Get-AuthenticodeSignature` on the installer will also show `Status : Valid`.
