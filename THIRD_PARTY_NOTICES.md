# Third-party notices

iSensei is licensed under Apache-2.0 (see `LICENSE`). Some files borrow code or ideas from other open-source projects. Each borrowed file is listed here with its source, copyright line and licence, and the full licence text is kept below.

When you copy or port code from another project:

1. Keep the original copyright line in a header comment of the file.
2. Add a row to the table.
3. Paste the project's licence text under "Licence texts" if it is not there yet.

Only MIT, BSD, Apache-2.0 or similarly permissive code. Never copy click/type automation, local HTTP bridges, self-updaters, hosted-backend defaults or analytics.

## Borrowed code

| iSensei file                        | Source (repo, path, commit)                                                                                                                                                   | Copyright                                                         | Licence |
| ----------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------- | ------- |
| `src-tauri/src/see/platform/win.rs` | prasanthsasikumar/openclicky, `windows/src/OpenClicky.Windows/Platform/` (`UiaSupport.cs`, `ScreenTextRecognizer.cs`, `ScreenCapture.cs`, `NativeMethods.cs`), commit fd10a48 | Copyright (c) 2026 Prasanth Sasikumar and OpenClicky contributors | MIT     |
| `src-tauri/src/see/candidates.rs`   | prasanthsasikumar/openclicky, `windows/src/OpenClicky.Core/Pointing/AccessibleElementLocator.cs`, commit fd10a48                                                              | Copyright (c) 2026 Prasanth Sasikumar and OpenClicky contributors | MIT     |
| `src-tauri/src/see/text.rs`         | prasanthsasikumar/openclicky, `windows/src/OpenClicky.Core/Pointing/AccessibleElementLocator.cs`, `ScreenTextLocator.cs`, commit fd10a48                                      | Copyright (c) 2026 Prasanth Sasikumar and OpenClicky contributors | MIT     |

Planned sources (from the v0.1 build plan): prasanthsasikumar/openclicky (`windows/`), unn-Known1/clickyX (overlay window setup), AbhishekVulla/clicky-windows (`locator.py`, `kb.py`), farzaa/clicky (design reference). All MIT.

## Dependencies

npm, Cargo and Python dependencies keep their own licences, recorded in `package-lock.json`, `src-tauri/Cargo.lock` and `sidecar/uv.lock`.

The default app icons in `src-tauri/icons/` are the Tauri project's placeholder icons (MIT/Apache-2.0) and will be replaced.

## Licence texts

### MIT (prasanthsasikumar/openclicky)

```text
MIT License

Copyright (c) 2026 Prasanth Sasikumar and OpenClicky contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
